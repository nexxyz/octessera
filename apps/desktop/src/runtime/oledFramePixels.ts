import {
  OLED_HEIGHT,
  OLED_WIDTH,
  type RuntimeOledFrameMessage,
} from '@octessera/device-contracts';

/** The pixels of a native OLED frame, or null when the frame is malformed. */
export function oledFramePixels(
  message: RuntimeOledFrameMessage,
): Uint8Array | null {
  if (
    message.width !== OLED_WIDTH ||
    message.height !== OLED_HEIGHT ||
    message.format !== 'rgb565be'
  ) {
    return null;
  }
  try {
    const decoded = atob(message.pixelsBase64);
    if (decoded.length !== OLED_WIDTH * OLED_HEIGHT * 2) return null;
    return Uint8Array.from(decoded, (char) => char.charCodeAt(0));
  } catch {
    return null;
  }
}
