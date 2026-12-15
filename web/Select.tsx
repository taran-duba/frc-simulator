import * as R from "@radix-ui/react-select";
import { Children, Fragment, isValidElement, useCallback, useState, type ReactElement, type ReactNode } from "react";

/** Radix reserves "" for "nothing selected", so an empty option value travels under this name. */
const EMPTY = "⁣empty";
const enc = (v: string) => (v === "" ? EMPTY : v);
const dec = (v: string) => (v === EMPTY ? "" : v);

type Opt = { value: string; label: ReactNode; disabled?: boolean };
type Group = { label?: string; options: Opt[] };
type OptionProps = { value?: string | number; children?: ReactNode; disabled?: boolean };
type GroupProps = { label?: string; children?: ReactNode };

const text = (n: ReactNode) => Children.toArray(n).join("");
const option = (el: ReactElement<OptionProps>): Opt => ({
  value: el.props.value === undefined ? text(el.props.children) : String(el.props.value),
  // A bare number label would be dropped when Radix portals it into the trigger if it is 0.
  label: typeof el.props.children === "number" ? String(el.props.children) : el.props.children,
  disabled: el.props.disabled,
});
/** Reads <option> and <optgroup> children the way a native select would. */
export function read(children: ReactNode, groups: Group[] = []): Group[] {
  for (const c of Children.toArray(children)) {
    if (!isValidElement(c)) continue;
    if (c.type === Fragment) read((c as ReactElement<{ children?: ReactNode }>).props.children, groups);
    else if (c.type === "optgroup") {
      const g = c as ReactElement<GroupProps>;
      const options = Children.toArray(g.props.children).filter(isValidElement) as ReactElement<OptionProps>[];
      groups.push({ label: g.props.label, options: options.map(option) });
    } else if (c.type === "option") {
      const last = groups.at(-1);
      if (last && last.label === undefined) last.options.push(option(c as ReactElement<OptionProps>));
      else groups.push({ options: [option(c as ReactElement<OptionProps>)] });
    }
  }
  return groups;
}
const Chevron = () => (
  <svg width="10" height="6" viewBox="0 0 10 6" aria-hidden="true">
    <path d="M1 1l4 4 4-4" fill="none" stroke="currentColor" strokeWidth="1.6" />
  </svg>
);
const Check = () => (
  <svg width="12" height="10" viewBox="0 0 12 10" aria-hidden="true">
    <path d="M1 5l3.5 3.5L11 1" fill="none" stroke="currentColor" strokeWidth="1.8" />
  </svg>
);

/**
 * Drop-in for a native <select>: same <option>/<optgroup> children, value as a string.
 * `release` drops focus after a pick so driving keys don't retype the choice.
 */
export function Select({
  value,
  defaultValue,
  onValueChange,
  children,
  release,
  disabled,
  name,
  className,
  "aria-label": label,
}: {
  value?: string | number;
  defaultValue?: string | number;
  onValueChange?: (value: string) => void;
  children: ReactNode;
  release?: boolean;
  disabled?: boolean;
  name?: string;
  className?: string;
  "aria-label"?: string;
}) {
  const groups = read(children);
  // A modal <dialog> sits in the top layer, so the menu must render inside it to be seen.
  const [host, setHost] = useState<HTMLElement | null>(null);
  const trigger = useCallback((n: HTMLButtonElement | null) => setHost(n?.closest("dialog") ?? null), []);
  // Like a native select, an uncontrolled one starts on its first option.
  const initial = defaultValue !== undefined ? String(defaultValue) : value === undefined ? groups[0]?.options[0]?.value : undefined;
  const items = (g: Group) =>
    g.options.map((o) => (
      <R.Item key={o.value} value={enc(o.value)} data-value={o.value} disabled={o.disabled} className="select-item">
        <R.ItemText>{o.label}</R.ItemText>
        <R.ItemIndicator className="select-check">
          <Check />
        </R.ItemIndicator>
      </R.Item>
    ));
  return (
    <R.Root
      value={value === undefined ? undefined : enc(String(value))}
      defaultValue={initial === undefined ? undefined : enc(initial)}
      onValueChange={(v) => onValueChange?.(dec(v))}
      disabled={disabled}
      name={name}
    >
      <R.Trigger ref={trigger} className={"select" + (className ? " " + className : "")} aria-label={label}>
        <R.Value />
        <R.Icon className="select-icon">
          <Chevron />
        </R.Icon>
      </R.Trigger>
      <R.Portal container={host ?? undefined}>
        <R.Content
          className="select-menu"
          position="popper"
          sideOffset={4}
          collisionPadding={8}
          onCloseAutoFocus={release ? (e) => e.preventDefault() : undefined}
        >
          <R.ScrollUpButton className="select-scroll up">
            <Chevron />
          </R.ScrollUpButton>
          <R.Viewport>
            {groups.map((g, i) =>
              g.label === undefined ? (
                items(g)
              ) : (
                <R.Group key={i}>
                  <R.Label className="select-group">{g.label}</R.Label>
                  {items(g)}
                </R.Group>
              ),
            )}
          </R.Viewport>
          <R.ScrollDownButton className="select-scroll">
            <Chevron />
          </R.ScrollDownButton>
        </R.Content>
      </R.Portal>
    </R.Root>
  );
}
