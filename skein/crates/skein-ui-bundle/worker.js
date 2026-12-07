// A page with a loader sends the compiled module to each new worker.
const compiled = new Promise(resolve => {
  self.addEventListener("message", event => resolve(event.data), {once: true});
});
Promise.all([glue, compiled])
  .then(([module, wasm]) => module.default({module_or_path: wasm}))
  .catch(error => setTimeout(() => { throw error; }, 0));
