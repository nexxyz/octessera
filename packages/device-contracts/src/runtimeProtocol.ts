import type { DeviceInput, NativeRuntimeSnapshot } from "./coreTypes";
import type { RuntimeErrorMetadata } from "./runtimeErrors";

export type RuntimeStatus = {
  state: "idle" | "running" | "paused" | "error";
  transport: "stopped" | "playing" | "paused";
  currentPpqnPulse: number;
  pendingResync: boolean;
  syncSource: "internal" | "external";
  message?: string;
  error?: RuntimeErrorMetadata;
};

type RuntimeDeviceInputMessage = {
  type: "device_input";
  input: DeviceInput;
  requestSnapshot?: boolean;
};

type RuntimeTransportPulseStepMessage = {
  type: "transport_pulse_step";
  pulses: number;
  source: "internal" | "external";
  atPpqnPulse?: number;
  requestSnapshot?: boolean;
};

export type RuntimeHostMessage =
  | RuntimeDeviceInputMessage
  | RuntimeTransportPulseStepMessage;

type RuntimeSnapshotMessage = {
  type: "snapshot";
  snapshot: NativeRuntimeSnapshot;
};
export type RuntimeOledFrameMessage = {
  type: "oled_frame";
  width: 128;
  height: 128;
  format: "rgb565be";
  pixelsBase64: string;
};
type RuntimeStatusMessage = {
  type: "runtime_status";
  status: RuntimeStatus;
};

export type RuntimeRunnerMessage =
  | RuntimeSnapshotMessage
  | RuntimeOledFrameMessage
  | RuntimeStatusMessage;
