import { useGamepad, useNavigationActions, useRunningGames } from "../../hooks";
import { type FocusDirection, GamepadService } from "../../services";
import { useNavigationStore } from "../../stores";
import { GamepadAxisDirection, GamepadButtonType } from "../../types";
import { type ReactNode, useCallback, useEffect, useRef } from "react";

interface NavigationInputProviderProps {
  children: ReactNode;
}

type HoldManagedButton = "a" | "b" | "x" | "y" | "start" | "select";
type HoldSession = {
  isPressed: boolean;
  holdTriggered: boolean;
  timerId: number | null;
  releaseTimerId: number | null;
};

/** O Steam aberto pode repetir o direcional do controle como setas do teclado. */
const MIRRORED_INPUT_MS = 90;
const HOLD_THRESHOLD_MS = 400;
const HOLD_RELEASE_GRACE_MS = 80;

function createInitialHoldSessions(): Record<HoldManagedButton, HoldSession> {
  return {
    a: {
      isPressed: false,
      holdTriggered: false,
      timerId: null,
      releaseTimerId: null,
    },
    b: {
      isPressed: false,
      holdTriggered: false,
      timerId: null,
      releaseTimerId: null,
    },
    x: {
      isPressed: false,
      holdTriggered: false,
      timerId: null,
      releaseTimerId: null,
    },
    y: {
      isPressed: false,
      holdTriggered: false,
      timerId: null,
      releaseTimerId: null,
    },
    start: {
      isPressed: false,
      holdTriggered: false,
      timerId: null,
      releaseTimerId: null,
    },
    select: {
      isPressed: false,
      holdTriggered: false,
      timerId: null,
      releaseTimerId: null,
    },
  };
}

function isEditableElement(element: EventTarget | null) {
  if (!(element instanceof HTMLElement)) {
    return false;
  }

  const tagName = element.tagName.toLowerCase();

  return (
    tagName === "input" ||
    tagName === "textarea" ||
    tagName === "select" ||
    element.isContentEditable
  );
}

function shouldIgnoreKeyboardNavigation(event: KeyboardEvent) {
  return (
    isEditableElement(event.target) || isEditableElement(document.activeElement)
  );
}

export function NavigationInputProvider({
  children,
}: Readonly<NavigationInputProviderProps>) {
  const {
    moveFocus,
    triggerPrimary,
    triggerItemPress,
    triggerItemHold,
    triggerScreenPress,
    triggerScreenHold,
    triggerScreenDirection,
    canResolveFocusedPrimaryAction,
    hasFocusedItemPressAction,
    hasFocusedItemHoldAction,
    hasScreenPressAction,
    hasScreenHoldAction,
  } = useNavigationActions();
  const {
    onButtonPressed,
    onStickMove,
    isButtonPressed,
    isActiveGamepadEvent,
    activeGamepadIndex,
  } = useGamepad();
  const currentFocusId = useNavigationStore((state) => state.currentFocusId);
  const isGameRunning = useRunningGames().size > 0;

  useEffect(() => {
    GamepadService.getInstance().setGameRunning(isGameRunning);
  }, [isGameRunning]);

  const lastMoveRef = useRef<{
    source: "keyboard" | "gamepad";
    direction: FocusDirection;
    at: number;
  } | null>(null);
  const move = useCallback(
    (
      direction: FocusDirection,
      source: "keyboard" | "gamepad",
      event?: KeyboardEvent
    ) => {
      const last = lastMoveRef.current;
      const now = performance.now();

      // O mesmo toque chegando pelos dois caminhos andaria duas casas.
      if (
        last?.direction === direction &&
        last.source !== source &&
        now - last.at < MIRRORED_INPUT_MS
      ) {
        return;
      }

      lastMoveRef.current = { source, direction, at: now };
      if (!triggerScreenDirection(direction, event)) moveFocus(direction);
    },
    [moveFocus, triggerScreenDirection]
  );

  const holdSessionsRef = useRef(createInitialHoldSessions());
  const warnedConflictsRef = useRef(new Set<string>());

  const warnActionConflict = useCallback(
    (
      mode: "press" | "hold",
      button: HoldManagedButton | "a" | "b" | "x" | "y"
    ) => {
      if (process.env.NODE_ENV === "production" || !currentFocusId) {
        return;
      }

      const warningKey = `${currentFocusId}:${mode}:${button}`;

      if (warnedConflictsRef.current.has(warningKey)) {
        return;
      }

      console.warn(
        `Navigation input conflict detected for ${mode}.${button}. The focused item "${currentFocusId}" and an active screen action both handle this input. The focused item will take priority. Remove one handler or move the screen action to a narrower scope to avoid ambiguous behavior.`
      );
      warnedConflictsRef.current.add(warningKey);
    },
    [currentFocusId]
  );

  const resetHoldSessions = useCallback(() => {
    const holdSessions = holdSessionsRef.current;

    (Object.keys(holdSessions) as HoldManagedButton[]).forEach((button) => {
      const session = holdSessions[button];

      if (session.timerId !== null) {
        globalThis.window.clearTimeout(session.timerId);
      }

      if (session.releaseTimerId !== null) {
        globalThis.window.clearTimeout(session.releaseTimerId);
      }

      session.isPressed = false;
      session.holdTriggered = false;
      session.timerId = null;
      session.releaseTimerId = null;
    });
  }, []);

  useEffect(() => {
    const handleKeyDown = (event: KeyboardEvent) => {
      if (shouldIgnoreKeyboardNavigation(event)) {
        return;
      }

      const key = event.key.toLowerCase();

      if (event.key === "ArrowUp" || key === "w") {
        event.preventDefault();
        move("up", "keyboard", event);
      }

      if (event.key === "ArrowLeft" || key === "a") {
        event.preventDefault();
        move("left", "keyboard", event);
      }

      if (event.key === "ArrowDown" || key === "s") {
        event.preventDefault();
        move("down", "keyboard", event);
      }

      if (event.key === "ArrowRight" || key === "d") {
        event.preventDefault();
        move("right", "keyboard", event);
      }

      if ((key === "x" || key === "y") && !event.repeat && !event.ctrlKey) {
        if (!triggerItemPress(key, event)) triggerScreenPress(key, event);
      }

      if (key === "m" && !event.repeat) {
        triggerScreenPress("start", event);
      }

      const isPrimaryKey =
        event.key === "Enter" || event.key === " " || key === "spacebar";

      if (isPrimaryKey && !event.repeat) {
        event.preventDefault();
        if (!triggerPrimary(event)) {
          triggerScreenPress("a", event);
        }
      }

      if (event.key === "Escape" && !event.repeat) {
        event.preventDefault();
        triggerScreenPress("b", event);
      }
    };

    globalThis.addEventListener("keydown", handleKeyDown);

    return () => {
      globalThis.removeEventListener("keydown", handleKeyDown);
    };
  }, [move, triggerItemPress, triggerPrimary, triggerScreenPress]);

  useEffect(() => {
    const unsubDpadUp = onButtonPressed(GamepadButtonType.DPAD_UP, (event) => {
      if (!isActiveGamepadEvent(event)) return;

      move("up", "gamepad");
    });

    const unsubDpadLeft = onButtonPressed(
      GamepadButtonType.DPAD_LEFT,
      (event) => {
        if (!isActiveGamepadEvent(event)) return;

        move("left", "gamepad");
      }
    );

    const unsubDpadDown = onButtonPressed(
      GamepadButtonType.DPAD_DOWN,
      (event) => {
        if (!isActiveGamepadEvent(event)) return;

        move("down", "gamepad");
      }
    );

    const unsubDpadRight = onButtonPressed(
      GamepadButtonType.DPAD_RIGHT,
      (event) => {
        if (!isActiveGamepadEvent(event)) return;

        move("right", "gamepad");
      }
    );

    const unsubStickUp = onStickMove(
      "left",
      GamepadAxisDirection.UP,
      (event) => {
        if (!isActiveGamepadEvent(event)) return;

        move("up", "gamepad");
      }
    );

    const unsubStickLeft = onStickMove(
      "left",
      GamepadAxisDirection.LEFT,
      (event) => {
        if (!isActiveGamepadEvent(event)) return;

        move("left", "gamepad");
      }
    );

    const unsubStickDown = onStickMove(
      "left",
      GamepadAxisDirection.DOWN,
      (event) => {
        if (!isActiveGamepadEvent(event)) return;

        move("down", "gamepad");
      }
    );

    const unsubStickRight = onStickMove(
      "left",
      GamepadAxisDirection.RIGHT,
      (event) => {
        if (!isActiveGamepadEvent(event)) return;

        move("right", "gamepad");
      }
    );

    return () => {
      unsubDpadUp();
      unsubDpadDown();
      unsubDpadLeft();
      unsubDpadRight();
      unsubStickUp();
      unsubStickDown();
      unsubStickLeft();
      unsubStickRight();
    };
  }, [isActiveGamepadEvent, move, onButtonPressed, onStickMove]);

  useEffect(() => {
    resetHoldSessions();
  }, [activeGamepadIndex, resetHoldSessions]);

  const isAPressed = isButtonPressed(GamepadButtonType.BUTTON_A);
  const isBPressed = isButtonPressed(GamepadButtonType.BUTTON_B);
  const isXPressed = isButtonPressed(GamepadButtonType.BUTTON_X);
  const isYPressed = isButtonPressed(GamepadButtonType.BUTTON_Y);
  const isStartPressed = isButtonPressed(GamepadButtonType.START);
  const isSelectPressed = isButtonPressed(GamepadButtonType.BACK);

  useEffect(() => {
    const holdSessions = holdSessionsRef.current;
    const buttonStates: Record<HoldManagedButton, boolean> = {
      a: isAPressed,
      b: isBPressed,
      x: isXPressed,
      y: isYPressed,
      start: isStartPressed,
      select: isSelectPressed,
    };

    const dispatchHold = (button: HoldManagedButton) => {
      if (button === "start" || button === "select") {
        return triggerScreenHold(button);
      }

      if (hasFocusedItemHoldAction(button) && hasScreenHoldAction(button)) {
        warnActionConflict("hold", button);
      }

      return triggerItemHold(button) || triggerScreenHold(button);
    };

    const dispatchPress = (button: HoldManagedButton) => {
      if (button === "a") {
        if (canResolveFocusedPrimaryAction() && hasScreenPressAction("a")) {
          warnActionConflict("press", "a");
        }

        return triggerPrimary() || triggerScreenPress("a");
      }

      if (button === "b") {
        return triggerScreenPress("b");
      }

      if (button === "x" || button === "y") {
        if (hasFocusedItemPressAction(button) && hasScreenPressAction(button)) {
          warnActionConflict("press", button);
        }

        return triggerItemPress(button) || triggerScreenPress(button);
      }

      if (button === "start" || button === "select") {
        return triggerScreenPress(button);
      }

      return false;
    };

    (Object.keys(buttonStates) as HoldManagedButton[]).forEach((button) => {
      const isPressed = buttonStates[button];
      const session = holdSessions[button];

      if (isPressed && !session.isPressed) {
        session.isPressed = true;
        session.holdTriggered = false;
        if (session.releaseTimerId !== null) {
          globalThis.window.clearTimeout(session.releaseTimerId);
          session.releaseTimerId = null;
        }
        session.timerId = globalThis.window.setTimeout(() => {
          const wasHandled = dispatchHold(button);

          if (wasHandled) {
            session.holdTriggered = true;
          }

          session.timerId = null;
        }, HOLD_THRESHOLD_MS);

        return;
      }

      if (isPressed && session.releaseTimerId !== null) {
        globalThis.window.clearTimeout(session.releaseTimerId);
        session.releaseTimerId = null;
        return;
      }

      if (!isPressed && session.isPressed) {
        const finalizeRelease = () => {
          if (session.timerId !== null) {
            globalThis.window.clearTimeout(session.timerId);
          }

          if (!session.holdTriggered) {
            dispatchPress(button);
          }

          session.isPressed = false;
          session.holdTriggered = false;
          session.timerId = null;
          session.releaseTimerId = null;
        };

        if (button === "y" && session.releaseTimerId === null) {
          session.releaseTimerId = globalThis.window.setTimeout(() => {
            finalizeRelease();
          }, HOLD_RELEASE_GRACE_MS);

          return;
        }

        finalizeRelease();
      }
    });
  }, [
    isAPressed,
    isBPressed,
    isXPressed,
    isYPressed,
    isStartPressed,
    isSelectPressed,
    triggerItemHold,
    triggerItemPress,
    triggerPrimary,
    triggerScreenHold,
    triggerScreenPress,
    canResolveFocusedPrimaryAction,
    hasFocusedItemPressAction,
    hasFocusedItemHoldAction,
    hasScreenPressAction,
    hasScreenHoldAction,
    warnActionConflict,
  ]);

  useEffect(() => {
    resetHoldSessions();
  }, [currentFocusId, resetHoldSessions]);

  useEffect(() => {
    warnedConflictsRef.current.clear();
  }, [currentFocusId]);

  useEffect(() => {
    return () => {
      resetHoldSessions();
    };
  }, [resetHoldSessions]);

  return children;
}
