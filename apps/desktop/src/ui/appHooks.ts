import { useEffect, useRef, useState } from 'react';
import {
  createKeyboardMapper,
  shouldPreventKeyboardDefault,
} from '../runtime/inputAdapters/keyboardAdapter';
import type { DeviceInput } from '@octessera/device-contracts';
import type { createSimulatorRuntime } from '../runtime/simulatorRuntime';

type AppRuntime = ReturnType<typeof createSimulatorRuntime>;
export type EncoderId = 'main' | `aux${number}`;
type AppSnapshot = ReturnType<AppRuntime['getSnapshot']>;

export function useRuntimeBindings(
  runtime: AppRuntime,
  setSnapshot: (snapshot: AppSnapshot) => void,
): void {
  useEffect(() => {
    const unsubscribeState = runtime.subscribe((snapshot) => {
      setSnapshot(snapshot);
    });
    runtime.start();
    return () => {
      unsubscribeState();
      runtime.stop();
    };
  }, [runtime, setSnapshot]);
}

export function bindKeyboardInputs(
  target: EventTarget,
  mapper: ReturnType<typeof createKeyboardMapper>,
  runtime: Pick<AppRuntime, 'dispatch'>,
  bumpDialPhase: (id: EncoderId | undefined, delta: number) => void,
): () => void {
  const dispatch = (inputs: DeviceInput[]) => {
    for (const input of inputs) {
      if (input.type === 'encoder_turn') bumpDialPhase(input.id, input.delta);
      runtime.dispatch(input);
    }
  };

  const onKey = (event: Event) => {
    const keyEvent = event as KeyboardEvent;
    if (shouldPreventKeyboardDefault(keyEvent)) event.preventDefault();
    dispatch(mapper.keydown(keyEvent));
  };

  const onKeyUp = (event: Event) => {
    const keyEvent = event as KeyboardEvent;
    if (shouldPreventKeyboardDefault(keyEvent)) event.preventDefault();
    dispatch(mapper.keyup(keyEvent));
  };

  const onBlur = () => {
    dispatch(mapper.releaseAll());
    runtime.dispatch({ type: 'button_shift', pressed: false });
    runtime.dispatch({ type: 'button_fn', pressed: false });
  };

  target.addEventListener('keydown', onKey);
  target.addEventListener('keyup', onKeyUp);
  target.addEventListener('blur', onBlur);
  return () => {
    target.removeEventListener('keydown', onKey);
    target.removeEventListener('keyup', onKeyUp);
    target.removeEventListener('blur', onBlur);
  };
}

export function useKeyboardBindings(
  runtime: AppRuntime,
  bumpDialPhase: (id: EncoderId | undefined, delta: number) => void,
): void {
  const [mapper] = useState(createKeyboardMapper);
  useEffect(
    () => bindKeyboardInputs(window, mapper, runtime, bumpDialPhase),
    [bumpDialPhase, mapper, runtime],
  );
}

/** Pixels of dial drag per detent: one turn each, never accelerated, like a hardware encoder. */
const DIAL_DRAG_DETENT_PX = 12;

export function useDialDragBindings(
  dialDrag: { id: EncoderId; y: number; acc: number } | null,
  setDialDrag: (next: { id: EncoderId; y: number; acc: number } | null) => void,
  turnDial: (id: EncoderId, delta: -1 | 1, turns: number) => void,
): void {
  const dragRef = useRef(dialDrag);
  const setDragRef = useRef(setDialDrag);
  const turnRef = useRef(turnDial);
  dragRef.current = dialDrag;
  setDragRef.current = setDialDrag;
  turnRef.current = turnDial;
  const dragging = dialDrag !== null;
  useEffect(() => {
    if (!dragging) return;
    const onMove = (event: MouseEvent) => {
      const drag = dragRef.current;
      if (!drag) return;
      if ((event.buttons & 1) === 0) {
        setDragRef.current(null);
        return;
      }
      const nextAcc = drag.acc + (drag.y - event.clientY);
      const turns = Math.trunc(Math.abs(nextAcc) / DIAL_DRAG_DETENT_PX);
      if (turns > 0) {
        turnRef.current(drag.id, nextAcc > 0 ? 1 : -1, turns);
      }
      const rest = nextAcc % DIAL_DRAG_DETENT_PX;
      setDragRef.current({ ...drag, y: event.clientY, acc: rest });
    };
    const onUp = () => setDragRef.current(null);
    window.addEventListener('mousemove', onMove);
    window.addEventListener('mouseup', onUp);
    window.addEventListener('blur', onUp);
    return () => {
      window.removeEventListener('mousemove', onMove);
      window.removeEventListener('mouseup', onUp);
      window.removeEventListener('blur', onUp);
    };
  }, [dragging]);
}
