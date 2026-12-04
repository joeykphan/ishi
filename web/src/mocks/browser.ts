import { setupWorker } from "msw/browser";
import { handlers, setMockLatency } from "./handlers";

export async function startMockWorker(): Promise<void> {
  setMockLatency(250);
  await setupWorker(...handlers).start({ onUnhandledFrame: "bypass", quiet: true });
}
