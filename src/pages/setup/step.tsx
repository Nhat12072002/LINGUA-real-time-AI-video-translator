import { type ReactNode, useEffect, useRef } from "react";

interface StepProps {
  title: string;
  description: ReactNode;
  /** The first step of a visit leaves the focus alone. */
  takesFocus: boolean;
  children: ReactNode;
}

/** The content of one step. A new step takes the focus, so that a screen reader says where the user is now. */
export function Step({ title, description, takesFocus, children }: StepProps) {
  const heading = useRef<HTMLHeadingElement>(null);
  const focuses = useRef(takesFocus);
  useEffect(() => {
    if (focuses.current) heading.current?.focus();
  }, []);
  return (
    <div className="fade-in-0 flex max-w-200 animate-in flex-col gap-5 duration-150">
      <header>
        <h2 ref={heading} tabIndex={-1} className="font-semibold text-2xl tracking-tight outline-none">
          {title}
        </h2>
        <p className="mt-1 max-w-prose text-pretty text-ink-2 text-md">{description}</p>
      </header>
      {children}
    </div>
  );
}
