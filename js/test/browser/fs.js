// What the tests use of `node:fs`. They run in a worker, which may wait for an answer.

function ask(method, address) {
  const request = new XMLHttpRequest();
  request.open(method, address, false);
  request.send();
  return request;
}
export const existsSync = (address) => ask("HEAD", address).status === 200;
export function readFileSync(address) {
  const { status, responseText } = ask("GET", address);
  if (status !== 200) throw new Error(`there is no ${address}`);
  return responseText;
}
