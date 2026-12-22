import { Fragment } from "react";
import type { ReactNode } from "react";
import { l } from "@shared/l";

/** Como l(), mas as variáveis podem ser elementos: lx("Nível {{n}}", { n: <b>5</b> }). */
export function lx(text: string, nodes: Record<string, ReactNode>): ReactNode {
  return l(text)
    .split(/(\{\{\w+\}\})/)
    .map((part, index) => {
      const name = /^\{\{(\w+)\}\}$/.exec(part)?.[1];
      return <Fragment key={index}>{name && name in nodes ? nodes[name] : part}</Fragment>;
    });
}
