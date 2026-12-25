// The module to test: that of the package, or the one in `HEARTWOOD_WASM`.
import { compile, load } from "../src/index.js";

const { HEARTWOOD_WASM: other } = process.env;
export const module = other ? await compile(new URL(`file://${other}`)) : await compile();
export const start = () => load(module);
