// Numerical audit reproduction; does not modify application code.
const assert = require("node:assert/strict");
const bez = (t, a, b) => 3*(1-t)**2*t*a + 3*(1-t)*t*t*b + t**3;
function ease(u) {
  let lo=0, hi=1;
  for (let i=0;i<60;i++) {
    const m=(lo+hi)/2;
    if (bez(m,0.42,0.58)<u) lo=m; else hi=m;
  }
  return bez((lo+hi)/2,0,1);
}
function integrate(end, steps) {
  let sum=0;
  for (let i=1;i<=steps;i++) sum+=(ease(end*(i-1)/steps)+ease(end*i/steps))*end/steps/2;
  return sum;
}
const sourceAlgorithm=500*integrate(1,16);
const reference=1000*integrate(0.5,100000);
console.log({sourceAlgorithmMs:sourceAlgorithm, referenceMs:reference, errorMs:sourceAlgorithm-reference});
assert.ok(Math.abs(sourceAlgorithm-250)<1e-8);
assert.ok(Math.abs(reference-85.625)<1e-6);
