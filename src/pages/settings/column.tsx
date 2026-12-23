import type { ReactNode } from "react";

/** The panels of a section. Long lines of text and far away controls are hard to follow, so it has a widest size. */
export const Column = ({ children }: { children: ReactNode }) => (
  <div className="flex max-w-200 flex-col gap-5">{children}</div>
);
