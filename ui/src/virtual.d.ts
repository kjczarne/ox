// Made by the build (ui/plugins.mjs): the plugins in this build, and those left out of it.
declare module "virtual:ox-plugins" {
  export const plugins: import("./plugins").PluginSpec[];
  export const absent: import("./plugins").AbsentPlugin[];
}
