// Writes main.js (what index.html loads) from main.ts by stripping the types,
// the way `node --experimental-strip-types` does.
import { stripTypeScriptTypes } from "node:module";
import { readFileSync, writeFileSync } from "node:fs";
writeFileSync("main.js", stripTypeScriptTypes(readFileSync("main.ts", "utf8")));
