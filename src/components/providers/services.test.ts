import { expect, it } from "vitest";
import { isThisComputer } from "./services";

it("recognises the same addresses of this computer as the backend", () => {
  const here = ["localhost:11434", "LOCALHOST", "ollama.localhost", "127.0.0.1:8000", "127.9.9.9", "[::1]:8000"];
  const elsewhere = ["nas.local", "192.168.1.5:8000", "localhost.example.com", "mylocalhost", "127.0.0.1.example.com", "[fe80::1]"];
  expect([...here, ...elsewhere].filter((host) => isThisComputer(`http://${host}/v1`))).toEqual(here);
});
