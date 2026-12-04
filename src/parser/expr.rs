use hashbrown::{HashMap, HashSet};
use swc_common::Span;
use swc_core::{
  common::{DUMMY_SP, Spanned},
  ecma::{
    ast::*,
    visit::{Visit, VisitMut, VisitMutWith},
  },
};
use swc_ecma_visit::VisitWith;

use crate::{
  ast::{
    ast_create_arg_expr, ast_create_expr_arrow_fn, ast_create_expr_call, ast_create_expr_ident,
    ast_create_expr_lit_bool,
  },
  common::{
    IntlType, JINGE_IMPORT_DYM_PATH_WATCHER, JINGE_IMPORT_EXPR_WATCHER, JINGE_IMPORT_INTL_WATCHER,
    JINGE_IMPORT_METHOD_PATH_WATCHER, JINGE_IMPORT_PATH_WATCHER, emit_error,
  },
  helper::parse_intl_call_args,
};

enum Root {
  None,
  // This,
  Id(Ident),
}
#[derive(Debug)]
pub struct SimpleExprParseResult {
  pub vm: Box<Expr>,
  // pub is_this: bool,
  pub path: Box<Expr>,
  pub not_op: i8,
}

#[derive(Debug)]
pub enum ExprParseResult {
  None,
  Simple(SimpleExprParseResult),
  Complex(Box<Expr>),
}

// type ExcludeRoots = Option<Rc<HashSet<Atom>>>;

pub struct ExprVisitor {
  no_watch: bool,
  expressions: Vec<Expr>,
  level: usize,
  simple_result: Option<SimpleExprParseResult>,
  intl_type: IntlType, // exclude_roots: ExcludeRoots,
  intl_nodes: HashSet<Span>,
  method_calls: HashMap<Span, bool>,
}

impl ExprVisitor {
  pub fn new(intl_type: IntlType) -> Self {
    Self::new_with_level(0, intl_type)
  }
  // pub fn new_with_exclude_roots(exclude_roots: ExcludeRoots) -> Self {
  //   Self::new_with_level(0, exclude_roots)
  // }
  fn new_with_level(level: usize, intl_type: IntlType) -> Self {
    Self {
      level,
      no_watch: false,
      expressions: vec![],
      simple_result: None,
      intl_type,
      intl_nodes: HashSet::new(),
      method_calls: HashMap::new(),
    }
  }

  pub fn parse(&mut self, expr: &Expr) -> ExprParseResult {
    expr.visit_with(&mut OptionalComputed);
    crate::scope::warn_snapshot_refs(expr);
    self.visit_expr(expr);
    if self.no_watch || self.expressions.is_empty() {
      return ExprParseResult::None;
    }
    if self.expressions.len() > 1 {
      // 如果有 >= 2 个 member expr ，则不可能是 simple result
      return ExprParseResult::Complex(self.covert(expr));
    }
    if let Some(mut sr) = self.simple_result.take() {
      // 如果表达式只包含一个 member expr，且整个表达式是：一个 member expr 或 ! + member expr 或 !! + member expr
      // 则作为 Simple Result 返回。也就是对于 {this.submitting} 或 {!this.submitting} 一类的写法简化生成的代码。
      let not_op: i8 = match expr {
        Expr::Member(_) => 0,
        Expr::OptChain(oc) if matches!(&*oc.base, OptChainBase::Member(_)) => 0,
        Expr::Unary(e) => match e.op {
          UnaryOp::Bang => match &*e.arg {
            Expr::Unary(e) => match &*e.arg {
              Expr::Member(_) => 2,
              Expr::OptChain(oc) if matches!(&*oc.base, OptChainBase::Member(_)) => 2,
              _ => -1,
            },
            Expr::Member(_) => 1,
            _ => -1,
          },
          _ => -1,
        },
        _ => -1,
      };

      if not_op >= 0 {
        sr.not_op = not_op;
        ExprParseResult::Simple(sr)
      } else {
        // println!("{:?}", self.expressions.first().unwrap());
        ExprParseResult::Complex(self.covert(expr))
      }
    } else {
      // 如果 simple_result 为 None，则说明第一个 member expr 有 computed 属性
      let x = self.covert(expr);
      ExprParseResult::Complex(x)
    }
  }
  fn pop_expression(&mut self) -> Box<Expr> {
    Box::new(self.expressions.pop().unwrap())
  }
  fn covert(&mut self, expr: &Expr) -> Box<Expr> {
    let mut expr = expr.clone();

    let mut rep = MemberExprReplaceVisitor::new(&self.intl_nodes, &self.method_calls);
    rep.visit_mut_expr(&mut expr);
    // println!("{:?}", expr);
    if matches!(&expr, Expr::Ident(_)) && self.expressions.len() == 1 {
      // 如果转换后的表达式是一个简单的 Ident，并且 expressions 只有一个，说明不需要使用 ExprWatcher 包裹。
      // 比如 state.arr[state.b] 最后会被替换为 ExprWatcher(DymPathWatcher(state, ['arr', PathWatcher(state, 'b')]), (v) => v)
      // 外层的 ExprWatcher 是不需要的，可以直接返回 DymPathWatcher
      return self.pop_expression();
    };

    let mut x = vec![];
    x.append(&mut self.expressions);
    let args = vec![
      ast_create_arg_expr(Box::new(Expr::Array(ArrayLit {
        span: DUMMY_SP,
        elems: x
          .into_iter()
          .map(|e| Some(ast_create_arg_expr(Box::new(e))))
          .collect(),
      }))),
      ast_create_arg_expr(ast_create_expr_arrow_fn(
        rep.params,
        Box::new(ArrowFunctionBody::Expr(Box::new(expr))),
      )),
    ];
    ast_create_expr_call(
      ast_create_expr_ident(JINGE_IMPORT_EXPR_WATCHER.local()),
      args,
    )
  }
  fn add_member(&mut self, node: &MemberExpr, method: Option<(bool, bool)>) {
    if self.no_watch {
      return;
    }
    crate::scope::warn_member(node);
    let mut mem_parser = MemberExprVisitor::new(self.level, self.intl_type);
    mem_parser.visit_member_expr(node);
    if mem_parser.meet_error || mem_parser.path.is_empty() || matches!(&mem_parser.root, Root::None)
    {
      self.no_watch = true;
      return;
    }

    let mut args: Vec<ExprOrSpread> = Vec::with_capacity(mem_parser.path.len() + 2);
    // let mut is_this = false;
    let target = match mem_parser.root {
      Root::Id(id) => Box::new(Expr::Ident(id)),
      Root::None => unreachable!(),
    };
    let watch_path = Box::new(Expr::Array(ArrayLit {
      span: DUMMY_SP,
      elems: mem_parser
        .path
        .into_iter()
        .map(|p| Some(ast_create_arg_expr(Box::new(p))))
        .collect(),
    }));

    if method.is_none() && self.level == 0 && !mem_parser.computed && self.expressions.is_empty() {
      // 如果没有 computed 属性，且是第一层的第一个 member expr，则先假设整个表达式都只有这一个 member expr 保存 vm 和 path
      // 待表达式整体全部 visit 结束后，再根据最终的结果看是否使用这个 simple result 作为返回数据。
      self.simple_result = Some(SimpleExprParseResult {
        vm: target.clone(),
        path: watch_path.clone(),
        not_op: 0,
        // is_this,
      })
    }

    args.push(ast_create_arg_expr(target));
    args.push(ast_create_arg_expr(watch_path));
    if let Some((optional_receiver, optional_call)) = method {
      if optional_receiver || optional_call {
        for value in [optional_receiver, optional_call] {
          args.push(ast_create_arg_expr(Box::new(Expr::Lit(Lit::Bool(
            Bool::from(value),
          )))));
        }
      }
    } else if self.level == 0 {
      args.push(ast_create_arg_expr(ast_create_expr_lit_bool(true)));
      // Literal paths are private to generated subscriptions. The runtime may
      // exclude them from notifications below unrelated root properties.
      if !mem_parser.computed {
        args.push(ast_create_arg_expr(ast_create_expr_lit_bool(true)));
      }
    }
    self.expressions.push(*ast_create_expr_call(
      ast_create_expr_ident(if method.is_some() {
        JINGE_IMPORT_METHOD_PATH_WATCHER.local()
      } else if mem_parser.computed {
        JINGE_IMPORT_DYM_PATH_WATCHER.local()
      } else {
        JINGE_IMPORT_PATH_WATCHER.local()
      }),
      args,
    ))
  }
  fn inner_parse(&mut self, expr: &Expr) -> Option<Box<Expr>> {
    self.visit_expr(expr);
    if self.no_watch || self.expressions.is_empty() {
      return None;
    }
    // 如果表达式整个是一个 MemberExpr，则不需要使用 ExprWatcher 进一步封装。
    Some(if matches!(expr, Expr::Member(_)) {
      self.pop_expression()
    } else {
      self.covert(expr)
    })
  }
}
impl Visit for ExprVisitor {
  // Function bodies/defaults execute when called, not when this value is built.
  fn visit_function(&mut self, _: &Function) {}
  fn visit_arrow_expr(&mut self, _: &ArrowExpr) {}
  fn visit_getter_prop(&mut self, node: &GetterProp) {
    node.key.visit_with(self);
  }
  fn visit_setter_prop(&mut self, node: &SetterProp) {
    node.key.visit_with(self);
  }
  fn visit_expr(&mut self, node: &Expr) {
    if self.no_watch {
      return;
    }
    node.visit_children_with(self);
  }
  fn visit_jsx_element(&mut self, node: &JSXElement) {
    emit_error(node.span(), "表达式中不能有 JSX Element 元素");
  }
  fn visit_jsx_fragment(&mut self, node: &JSXFragment) {
    emit_error(node.span(), "表达式中不能有 JSX Fragment 元素");
  }
  fn visit_member_expr(&mut self, node: &MemberExpr) {
    self.add_member(node, None);
  }
  fn visit_opt_chain_expr(&mut self, node: &OptChainExpr) {
    if let OptChainBase::Call(call) = node.base.as_ref()
      && let Some((member, optional_receiver)) = method_callee(&call.callee)
    {
      self.add_member(member, Some((optional_receiver, node.optional)));
      self.method_calls.insert(call.span, optional_receiver);
      for arg in &call.args {
        arg.visit_with(self);
      }
    } else {
      node.visit_children_with(self);
    }
  }
  fn visit_call_expr(&mut self, node: &CallExpr) {
    if let IntlType::Enabled(drop_default_text) = self.intl_type
      && matches!(&node.callee, Callee::Expr(callee) if matches!(&**callee, Expr::Ident(name) if crate::scope::is_intl_t(name)))
    {
      // 当前已经配置启用了多语言能力，且 call 表达式是 t() 函数，则转换为多语言。
      let args = parse_intl_call_args(&node.args, drop_default_text);
      let params_watch = args.get(1).and_then(|arg| {
        ExprVisitor::new_with_level(self.level, self.intl_type).inner_parse(&arg.expr)
      });
      // Watch locale without evaluating parameter expressions a second time.
      let locale = ast_create_expr_call(
        ast_create_expr_ident(JINGE_IMPORT_INTL_WATCHER.local()),
        if params_watch.is_some() {
          vec![args[0].clone()]
        } else {
          args.clone()
        },
      );
      let watcher = if let Some(params_watch) = params_watch {
        let params: Ident = "$jg$intlParams".into();
        let mut call_args = args;
        call_args[1].expr = ast_create_expr_ident(params.clone());
        let call = ast_create_expr_call(
          match &node.callee {
            Callee::Expr(callee) => callee.clone(),
            _ => unreachable!(),
          },
          call_args,
        );
        ast_create_expr_call(
          ast_create_expr_ident(JINGE_IMPORT_EXPR_WATCHER.local()),
          vec![
            ast_create_arg_expr(Box::new(Expr::Array(ArrayLit {
              span: DUMMY_SP,
              elems: vec![
                Some(ast_create_arg_expr(locale)),
                Some(ast_create_arg_expr(params_watch)),
              ],
            }))),
            ast_create_arg_expr(ast_create_expr_arrow_fn(
              vec![
                Pat::Ident(BindingIdent::from(Ident::from("$jg$locale"))),
                Pat::Ident(BindingIdent::from(params)),
              ],
              Box::new(ArrowFunctionBody::Expr(call)),
            )),
          ],
        )
      } else {
        locale
      };
      self.expressions.push(*watcher);
      self.intl_nodes.insert(node.span);
    } else if let Callee::Expr(callee) = &node.callee
      && let Some((member, optional_receiver)) = method_callee(callee)
    {
      self.add_member(member, Some((optional_receiver, false)));
      self.method_calls.insert(node.span, optional_receiver);
      for arg in &node.args {
        arg.visit_with(self);
      }
    } else {
      node.visit_children_with(self);
    }
  }
}

// Parentheses preserve a member call receiver; parentheses inside its object end an optional chain.
fn receiver_optional(expr: &Expr) -> bool {
  match expr {
    Expr::Member(member) => receiver_optional(&member.obj),
    Expr::OptChain(chain) => {
      chain.optional
        || match chain.base.as_ref() {
          OptChainBase::Member(member) => receiver_optional(&member.obj),
          _ => false,
        }
    }
    _ => false,
  }
}
/// Path watchers evaluate computed keys eagerly. Check the original chain before
/// flattening loses its short-circuit boundaries, including method receivers.
struct OptionalComputed;
impl OptionalComputed {
  fn member(&mut self, node: &MemberExpr, optional: bool) {
    if (optional || receiver_optional(&node.obj))
      && let MemberProp::Computed(key) = &node.prop
      && !matches!(key.expr.as_ref(), Expr::Lit(Lit::Str(_) | Lit::Num(_)))
    {
      emit_error(
        key.span,
        "暂不支持可选链短路范围内的动态计算属性（非字面量键），以避免提前求值",
      );
    }
    node.visit_children_with(self);
  }
}
impl Visit for OptionalComputed {
  // Deferred bodies stay ordinary JS, matching dependency collection.
  fn visit_function(&mut self, _: &Function) {}
  fn visit_arrow_expr(&mut self, _: &ArrowExpr) {}
  fn visit_getter_prop(&mut self, node: &GetterProp) {
    node.key.visit_with(self);
  }
  fn visit_setter_prop(&mut self, node: &SetterProp) {
    node.key.visit_with(self);
  }
  fn visit_member_expr(&mut self, node: &MemberExpr) {
    self.member(node, false);
  }
  fn visit_opt_chain_expr(&mut self, node: &OptChainExpr) {
    if let OptChainBase::Member(member) = &*node.base {
      self.member(member, node.optional);
    } else {
      node.visit_children_with(self);
    }
  }
}

fn method_callee(expr: &Expr) -> Option<(&MemberExpr, bool)> {
  match expr {
    Expr::Member(member) => Some((member, receiver_optional(&member.obj))),
    Expr::Paren(paren) => method_callee(&paren.expr),
    Expr::OptChain(chain) => match chain.base.as_ref() {
      OptChainBase::Member(member) => {
        Some((member, chain.optional || receiver_optional(&member.obj)))
      }
      _ => None,
    },
    _ => None,
  }
}

struct MemberExprReplaceVisitor<'a> {
  count: usize,
  params: Vec<Pat>,
  intl_nodes: &'a HashSet<Span>,
  method_calls: &'a HashMap<Span, bool>,
}
impl<'a> MemberExprReplaceVisitor<'a> {
  fn new(intl_nodes: &'a HashSet<Span>, method_calls: &'a HashMap<Span, bool>) -> Self {
    Self {
      count: 0,
      params: vec![],
      intl_nodes,
      method_calls,
    }
  }
  fn get_alias_ident(&mut self) -> Expr {
    let id = Ident::from(format!("$jg$a{}", self.count));
    let p = Pat::Ident(BindingIdent {
      id: id.clone(),
      type_ann: None,
    });
    self.params.push(p);
    self.count += 1;
    Expr::Ident(id)
  }
}
impl<'a> VisitMut for MemberExprReplaceVisitor<'a> {
  // Keep replacement traversal identical to dependency collection.
  fn visit_mut_function(&mut self, _: &mut Function) {}
  fn visit_mut_arrow_expr(&mut self, _: &mut ArrowExpr) {}
  fn visit_mut_getter_prop(&mut self, node: &mut GetterProp) {
    node.key.visit_mut_with(self);
  }
  fn visit_mut_setter_prop(&mut self, node: &mut SetterProp) {
    node.key.visit_mut_with(self);
  }
  fn visit_mut_expr(&mut self, node: &mut Expr) {
    match node {
      Expr::OptChain(oc) => {
        if let OptChainBase::Member(_) = oc.base.as_ref() {
          *node = self.get_alias_ident()
        } else if let OptChainBase::Call(call) = oc.base.as_mut()
          && let Some(optional_receiver) = self.method_calls.get(&call.span).copied()
        {
          call.callee = Box::new(self.get_alias_ident());
          oc.optional |= optional_receiver;
          for arg in &mut call.args {
            arg.visit_mut_with(self);
          }
        } else {
          node.visit_mut_children_with(self);
        }
      }
      Expr::Member(_) => *node = self.get_alias_ident(),
      Expr::Call(c) => {
        if self.intl_nodes.contains(&c.span) {
          *node = self.get_alias_ident();
        } else if self.method_calls.contains_key(&c.span) {
          c.callee = Callee::Expr(Box::new(self.get_alias_ident()));
          for arg in &mut c.args {
            arg.visit_mut_with(self);
          }
        } else {
          node.visit_mut_children_with(self);
        }
      }
      _ => node.visit_mut_children_with(self),
    }
  }
}

struct MemberExprVisitor {
  root: Root,
  path: Vec<Expr>,
  meet_error: bool,
  // meet_private: bool,
  level: usize,
  computed: bool,
  intl_type: IntlType, // exclude_roots: ExcludeRoots,
}
impl MemberExprVisitor {
  fn new(level: usize, intl_type: IntlType) -> Self {
    Self {
      level,
      intl_type,
      root: Root::None,
      path: vec![],
      meet_error: false,
      // meet_private: false,
      computed: false,
      // exclude_roots,
    }
  }
}
impl Visit for MemberExprVisitor {
  fn visit_member_expr(&mut self, node: &MemberExpr) {
    match node.obj.as_ref() {
      // Expr::This(_) => {
      //   self.root = Root::This;
      // }
      Expr::Ident(id) => {
        // if let Some(exclude_roots) = &self.exclude_roots {
        //   if exclude_roots.contains(&id.sym) {
        //     self.meet_private = true;
        //   } else {
        //     self.root = Root::Id(id.clone());
        //   }
        // } else {
        //   self.root = Root::Id(id.clone());
        // }
        self.root = Root::Id(id.clone());
      }
      Expr::Member(expr) => {
        self.visit_member_expr(expr);
      }
      Expr::OptChain(expr) => match expr.base.as_ref() {
        OptChainBase::Call(call) => {
          emit_error(
            call.span(),
            "暂不支持该 Call 表达式作为 Member Expr 的 object",
          );
          self.meet_error = true;
        }
        OptChainBase::Member(mem) => {
          self.visit_member_expr(mem);
        }
      },
      Expr::Call(call) => {
        // TODO: 支持形如 `state.a().b.c` 这样的，函数调用的结果作为 ViewModel 进一步取其上的属性。
        // 这种情况会比较复杂，因为 watch 的目标是动态的，需要用 PathWatcher/DymPathWatcher/ExprWatcher 之外更复杂的 watcher 机制来支持。
        // 后续如果这种情况是刚需再考虑支持。
        emit_error(
          call.span(),
          "暂不支持该 Call 表达式作为 Member Expr 的 object",
        );
        self.meet_error = true;
      }
      _ => {
        emit_error(node.obj.span(), "不支持该类型的表达式");
        self.meet_error = true;
      }
    }
    if self.meet_error {
      return;
    }
    match &node.prop {
      MemberProp::Ident(id) => {
        self
          .path
          .push(Expr::Lit(Lit::Str(Str::from(id.sym.clone()))));
      }
      MemberProp::PrivateName(v) => {
        emit_error(v.span(), "不支持 PrivateName");
        self.meet_error = true;
      }
      MemberProp::Computed(c) => {
        let expr = c.expr.as_ref();
        match expr {
          Expr::Lit(v) => match v {
            Lit::Str(_) | Lit::Num(_) => self.path.push(Expr::Lit(v.clone())),
            _ => {
              self.meet_error = true;
              emit_error(v.span(), "不支持该常量作为属性");
            }
          },

          Expr::Ident(id) => {
            crate::scope::warn_mutable_key(id);
            self.path.push(Expr::Ident(id.clone()));
          }
          _ => {
            if let Some(result) =
              ExprVisitor::new_with_level(self.level + 1, self.intl_type).inner_parse(expr)
            {
              self.computed = true;
              self.path.push(*result);
            } else {
              self.meet_error = true;
            }
          }
        }
      }
    }
  }
}
