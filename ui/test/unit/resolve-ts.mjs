// Lets the unit tests import app modules that use extensionless relative imports (as Vite
// allows): "./math" resolves to "./math.ts".
import { register } from "node:module";

const hook = `
export async function resolve(spec, ctx, next) {
  try {
    return await next(spec, ctx);
  } catch (e) {
    if ((spec.startsWith("./") || spec.startsWith("../")) && !/\\.[cm]?[jt]sx?$/.test(spec)) return next(spec + ".ts", ctx);
    throw e;
  }
}`;
register("data:text/javascript," + encodeURIComponent(hook));
