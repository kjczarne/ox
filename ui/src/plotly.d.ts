// plotly.js-dist-min ships no types; Ox only calls newPlot and purge (render/outputs.ts).
declare module "plotly.js-dist-min" {
  const Plotly: unknown;
  export default Plotly;
}
