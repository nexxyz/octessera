export type RuntimeErrorMetadata = {
  domain:
    | "runtime"
    | "storage"
    | "midi"
    | "sample"
    | "audio"
    | "recording"
    | "serialization";
  code: string;
  operation: string;
  recovery: "retry" | "retain_last_good" | "stop_and_silence";
  requestId?: string;
  revision?: number;
  message?: string;
};
