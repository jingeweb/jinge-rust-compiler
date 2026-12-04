import { textRenderFn as textRenderFn$jg$, renderIntlText as renderIntlText$jg$, renderIntlTextWithParams as renderIntlTextWithParams$jg$, renderIntlRichText as renderIntlRichText$jg$, createEle as createEle$jg$, createEleA as createEleA$jg$, createSVGEle as createSVGEle$jg$, createSVGEleA as createSVGEleA$jg$, CONTEXT as CONTEXT$jg$, createTextNode as createTextNode$jg$, setTextContent as setTextContent$jg$, vm as vm$jg$, addEvent as addEvent$jg$, setAttribute as setAttribute$jg$, setRefForComponent as setRefForComponent$jg$, ROOT_NODES as ROOT_NODES$jg$, ComponentHost as ComponentHost$jg$, watchForDOMEventBind as watchForDOMEventBind$jg$, watchPathForDOMEventBind as watchPathForDOMEventBind$jg$, NON_ROOT_COMPONENT_NODES as NON_ROOT_COMPONENT_NODES$jg$, renderSlotFunction as renderSlotFunction$jg$, renderFunctionComponent as renderFunctionComponent$jg$, IntlWatcher as IntlWatcher$jg$, PathWatcher as PathWatcher$jg$, DymPathWatcher as DymPathWatcher$jg$, ExprWatcher as ExprWatcher$jg$, watchForRender as watchForRender$jg$, watchPathForRender as watchPathForRender$jg$, watchPathForRender2 as watchPathForRender2$jg$, If as If$jg$, For as For$jg$, KEY_DATA as KEY_DATA$jg$, KEY_INDEX as KEY_INDEX$jg$ } from "jinge";
import { vm } from 'jinge';
export const state = vm({
    groups: [
        {
            id: 1,
            items: [
                {
                    id: 2,
                    name: 'a'
                }
            ]
        }
    ]
});
export function A(attrs$jg$, rthost$jg$) {
    return [
        (()=>{
            const $jg$ = createEle$jg$("div", ...(()=>{
                const attrs$jg$ = vm$jg$({
                    "key": "id",
                    "slot:default": (each$jg$0, host$jg$)=>[
                            (()=>{
                                const $jg$ = createEle$jg$("section", ...(()=>{
                                    const attrs$jg$ = vm$jg$({
                                        "key": "id",
                                        "slot:default": (each$jg$1, host$jg$)=>[
                                                (()=>{
                                                    const $jg$ = createEle$jg$("p", (()=>{
                                                        const $jg$ = createTextNode$jg$("");
                                                        watchPathForRender$jg$(each$jg$1, [
                                                            "data",
                                                            "name"
                                                        ], ($jg$v)=>setTextContent$jg$($jg$, $jg$v), host$jg$);
                                                        return $jg$;
                                                    })());
                                                    host$jg$[ROOT_NODES$jg$].push($jg$);
                                                    return $jg$;
                                                })()
                                            ]
                                    });
                                    watchPathForRender$jg$(each$jg$0, [
                                        "data",
                                        "items"
                                    ], ($jg$v)=>attrs$jg$["loop"] = $jg$v, host$jg$);
                                    const $jg$ = new ComponentHost$jg$(host$jg$[CONTEXT$jg$]);
                                    host$jg$[NON_ROOT_COMPONENT_NODES$jg$].push($jg$);
                                    return renderFunctionComponent$jg$($jg$, For$jg$, attrs$jg$, true);
                                })());
                                host$jg$[ROOT_NODES$jg$].push($jg$);
                                return $jg$;
                            })()
                        ]
                });
                watchPathForRender$jg$(state, [
                    "groups"
                ], ($jg$v)=>attrs$jg$["loop"] = $jg$v, rthost$jg$);
                const $jg$ = new ComponentHost$jg$(rthost$jg$[CONTEXT$jg$]);
                rthost$jg$[NON_ROOT_COMPONENT_NODES$jg$].push($jg$);
                return renderFunctionComponent$jg$($jg$, For$jg$, attrs$jg$, true);
            })());
            rthost$jg$[ROOT_NODES$jg$].push($jg$);
            return $jg$;
        })()
    ];
}
