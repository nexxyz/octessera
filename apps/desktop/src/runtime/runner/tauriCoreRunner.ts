import type {
  RuntimeHostMessage,
  RuntimeRunnerMessage,
} from '@octessera/device-contracts';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

export type RuntimeMessagesBatch = {
  seq: number;
  messages: RuntimeRunnerMessage[];
};

type RuntimePayloadRecord = {
  seq?: unknown;
  messages?: unknown;
};

export function normalizeRuntimeBatch(payload: unknown): RuntimeMessagesBatch {
  const record = (
    typeof payload === 'object' && payload !== null ? payload : {}
  ) as RuntimePayloadRecord;
  const seq = Number(record.seq ?? 0);
  return {
    seq: Number.isSafeInteger(seq) && seq >= 0 ? seq : 0,
    messages: Array.isArray(record.messages)
      ? (record.messages as RuntimeRunnerMessage[])
      : [],
  };
}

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

class TauriCoreRunnerClient {
  async dispatchRuntime(
    message: RuntimeHostMessage,
  ): Promise<RuntimeMessagesBatch> {
    const payload = await withTimeout(
      invoke<unknown>('runtime_dispatch', { message }),
      IPC_TIMEOUT,
    );
    return normalizeRuntimeBatch(payload);
  }

  async listenRuntimeMessages(
    handler: (batch: RuntimeMessagesBatch) => void,
  ): Promise<() => void> {
    if (typeof window === 'undefined' || !('__TAURI_INTERNALS__' in window))
      return () => {};
    const unlisten = await listen<unknown>('runtime_messages', (evt) => {
      handler(normalizeRuntimeBatch(evt.payload));
    });
    return unlisten;
  }
}

export const tauriCoreRunner = new TauriCoreRunnerClient();
