import { type JSX, type ParentComponent, splitProps } from "solid-js";
import { tv } from "tailwind-variants";

const errorBannerStyle = tv({
  base: "rounded-lg bg-red-500/15 p-3 text-red-700 ring-1 ring-red-500/20 dark:text-red-400",
});

export type ErrorBannerProps = JSX.HTMLAttributes<HTMLDivElement>;

export const ErrorBanner: ParentComponent<ErrorBannerProps> = (props) => {
  const [local, rest] = splitProps(props, ["class"]);
  return <div class={errorBannerStyle({ class: local.class })} {...rest} />;
};
