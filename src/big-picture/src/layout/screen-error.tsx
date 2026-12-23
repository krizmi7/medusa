import { logger } from "@renderer/logger";
import { l } from "@shared/l";
import { Component, type ErrorInfo, type ReactNode } from "react";
import { FocusItem, VerticalFocusGroup } from "../components";
import "./screen-error.scss";

interface ScreenErrorProps {
  children: ReactNode;
}

/**
 * Uma tela com erro mostra um aviso só no lugar dela: o topo, o menu e as outras telas continuam
 * funcionando. Trocar de tela limpa o aviso (o App usa o endereço como `key`).
 */
export class ScreenError extends Component<
  ScreenErrorProps,
  { hasFailed: boolean }
> {
  state = { hasFailed: false };

  static getDerivedStateFromError() {
    return { hasFailed: true };
  }

  componentDidCatch(error: Error, info: ErrorInfo) {
    logger.error("Big Picture: tela com erro", error, info.componentStack);
    // Vai também para o registro do Medusa.exe (medusa-host.txt).
    globalThis.window.dispatchEvent(
      new ErrorEvent("error", { error, message: error.message })
    );
  }

  render() {
    if (!this.state.hasFailed) return this.props.children;

    return (
      <VerticalFocusGroup regionId="screen-error" asChild>
        <section className="screen-error">
          <h1>{l("Esta tela não abriu")}</h1>
          <p>{l("As outras telas continuam funcionando.")}</p>
          <FocusItem id="screen-error-retry" asChild>
            <button
              type="button"
              onClick={() => this.setState({ hasFailed: false })}
            >
              {l("Tentar de novo")}
            </button>
          </FocusItem>
        </section>
      </VerticalFocusGroup>
    );
  }
}
