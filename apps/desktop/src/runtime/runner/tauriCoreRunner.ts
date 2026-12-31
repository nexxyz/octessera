import type {
  RuntimeHostMessage,
  RuntimeRunnerMessage,
} from '@octessera/device-contracts';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

/** The native runtime: it takes messages, and all its output comes in order as events. */
export type RuntimeRunnerClient = {
  dispatchRuntime(message: RuntimeHostMessage): Promise<void>;
  listenRuntimeMessages(
    handler: (messages: RuntimeRunnerMessage[]) => void,
  ): Promise<() => void>;
};

const IPC_TIMEOUT = 4_000;

function withTimeout<R>(promise: Promise<R>, ms: number): Promise<R> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const timeout = new Promise<R>((_, reject) => {
    timer = setTimeout(
      () => reject(new Error(`Tauri IPC timed out after ${ms}ms`)),
      ms,
    );
  });
  return Promise.race([promise, timeout]).finally(() => clearTimeout(timer));
}

export const tauriCoreRunner: RuntimeRunnerClient = {
  dispatchRuntime: (message) =>
    withTimeout(invoke<void>('runtime_dispatch', { message }), IPC_TIMEOUT),
  listenRuntimeMessages: (handler) =>
    listen<RuntimeRunnerMessage[]>('runtime_messages', (event) =>
      handler(event.payload),
    ),
};
