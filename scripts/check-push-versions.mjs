import { execFileSync } from 'node:child_process';
import { createInterface } from 'node:readline';

// Git supplies one line per ref. Read its tree so uncommitted edits cannot mask a mismatch.
for await (const line of createInterface({ input: process.stdin })) {
  const [ref, oid] = line.split(' ');
  if (/^0+$/.test(oid)) continue; // Deleting a remote ref.

  const manifest = execFileSync('git', ['show', `${oid}:package.json`], { encoding: 'utf8' });
  const { version, optionalDependencies = {} } = JSON.parse(manifest);
  const platformDirs = execFileSync('git', ['ls-tree', '-d', '--name-only', `${oid}:platform`], {
    encoding: 'utf8',
  });
  const names = new Set(
    Object.keys(optionalDependencies).filter((n) => n.startsWith('jinge-compiler-')),
  );
  for (const dir of platformDirs.trim().split('\n').filter(Boolean)) {
    names.add(`jinge-compiler-${dir}`);
  }

  for (const name of names) {
    const declared = optionalDependencies[name];
    if (declared !== version) {
      console.error(
        `${ref}: optionalDependencies[${name}] = ${declared ?? '(missing)'}, expected ${version}`,
      );
      process.exitCode = 1;
    }
  }
}
