// Compares the types with the code: they compile, and they have the same members.

import assert from "node:assert/strict";
import { existsSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { test } from "node:test";
import * as code from "../src/index.js";

const installed = existsSync(new URL("../node_modules/typescript", import.meta.url));

test("the types fit the code", { skip: !installed && "run npm install" }, async () => {
  const { default: ts } = await import("typescript");
  const program = ts.createProgram([fileURLToPath(new URL("types.ts", import.meta.url))], {
    strict: true,
    noEmit: true,
    target: ts.ScriptTarget.ESNext,
    module: ts.ModuleKind.ESNext,
    moduleResolution: ts.ModuleResolutionKind.Bundler,
    lib: ["lib.esnext.d.ts", "lib.dom.d.ts", "lib.dom.iterable.d.ts"],
    types: [],
  });
  const wrong = ts.getPreEmitDiagnostics(program).map((d) => {
    const line = d.file?.getLineAndCharacterOfPosition(d.start).line;
    return `${d.file?.fileName}:${line + 1} ${ts.flattenDiagnosticMessageText(d.messageText, " ")}`;
  });
  assert.deepEqual(wrong, []);

  // A project for Node that knows neither a page nor the types of Node.
  const bareFile = fileURLToPath(new URL("../src/worker.d.ts", import.meta.url));
  const bare = ts.createProgram([bareFile], {
    strict: true, noEmit: true, target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ESNext,
    moduleResolution: ts.ModuleResolutionKind.Bundler, lib: ["lib.es2022.d.ts"], types: [],
  });
  const missing = ts.getPreEmitDiagnostics(bare).map((d) => ts.flattenDiagnosticMessageText(d.messageText, " "));
  assert.deepEqual(missing, []);

  const checker = program.getTypeChecker();
  const file = program.getSourceFiles().find((f) => f.fileName.endsWith("src/index.d.ts"));
  const said = checker.getExportsOfModule(checker.getSymbolAtLocation(file));
  const values = said.filter((s) => s.flags & ts.SymbolFlags.Value);
  assert.deepEqual(values.map((s) => s.name).sort(), Object.keys(code).sort());
  for (const symbol of values.filter((s) => s.flags & ts.SymbolFlags.Class)) {
    const { prototype } = code[symbol.name];
    const own = Object.getOwnPropertyNames(prototype);
    const real = own.filter((n) => n !== "constructor" && !n.startsWith("_"));
    const members = [...symbol.members.values()].map((m) => m.escapedName);
    for (const name of real) assert.ok(members.includes(name), `${symbol.name}.${name} has no type`);
    // Fields are made by the constructor, so the prototype does not have them.
    for (const name of members.filter((n) => !n.startsWith("__") && !["kind", "kernel", "notes"].includes(n)))
      assert.ok(name in prototype, `${symbol.name}.${name} is not in the code`);
  }
});
