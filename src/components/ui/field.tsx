import * as React from "react";
import { ChevronsUpDown, OctagonAlert, Search, X } from "lucide-react";
import { cn } from "@/lib/cn";

const control =
  "w-full rounded-md border border-line-strong bg-surface text-body text-fg placeholder:text-fg-tertiary transition-colors duration-[140ms] hover:border-fg-secondary focus:border-accent focus-visible:outline-[3px] focus-visible:outline-offset-0 focus-visible:outline-[var(--focus-halo)] disabled:bg-inset disabled:text-fg-disabled aria-[invalid=true]:border-danger-solid";

export const Input = React.forwardRef<HTMLInputElement, React.InputHTMLAttributes<HTMLInputElement> & { inputSize?: "sm" | "md" | "lg" }>(
  ({ className, inputSize = "md", ...props }, ref) => (
    <input
      ref={ref}
      className={cn(control, inputSize === "sm" ? "h-7 px-2" : inputSize === "lg" ? "h-10 px-3" : "h-8 px-2.5", className)}
      {...props}
    />
  ),
);
Input.displayName = "Input";

export const Textarea = React.forwardRef<HTMLTextAreaElement, React.TextareaHTMLAttributes<HTMLTextAreaElement>>(
  ({ className, ...props }, ref) => <textarea ref={ref} className={cn(control, "min-h-20 px-3 py-2 leading-[1.5]", className)} {...props} />,
);
Textarea.displayName = "Textarea";

export const Select = React.forwardRef<HTMLSelectElement, React.SelectHTMLAttributes<HTMLSelectElement> & { inputSize?: "sm" | "md" }>(
  ({ className, inputSize = "md", children, ...props }, ref) => (
    <span className={cn("relative inline-flex", className?.includes("w-") ? "" : "w-full", className)}>
      <select ref={ref} className={cn(control, "appearance-none", inputSize === "sm" ? "h-7 pl-2 pr-7 text-callout" : "h-8 pl-2.5 pr-8")} {...props}>
        {children}
      </select>
      <ChevronsUpDown className="pointer-events-none absolute right-2 top-1/2 size-3.5 -translate-y-1/2 text-fg-tertiary" aria-hidden />
    </span>
  ),
);
Select.displayName = "Select";

interface FieldProps {
  label: React.ReactNode;
  htmlFor?: string;
  optional?: boolean;
  help?: React.ReactNode;
  error?: string | null;
  children: React.ReactNode;
  className?: string;
}

/** Label above, help/error below (DESIGN_SYSTEM §6.4). */
export function Field({ label, htmlFor, optional, help, error, children, className }: FieldProps) {
  const id = React.useId();
  const helpId = `${id}-help`;
  const child = React.isValidElement(children)
    ? React.cloneElement(children as React.ReactElement<Record<string, unknown>>, {
        "aria-describedby": help || error ? helpId : undefined,
        "aria-invalid": error ? true : undefined,
      })
    : children;
  return (
    <div className={cn("flex flex-col gap-1.5", className)}>
      <label htmlFor={htmlFor} className="text-callout font-medium text-fg">
        {label}
        {optional && <span className="ml-1 font-normal text-fg-tertiary">Optional</span>}
      </label>
      {child}
      {error ? (
        <p id={helpId} className="flex items-center gap-1 text-caption text-danger-fg">
          <OctagonAlert className="size-3" aria-hidden />
          {error}
        </p>
      ) : help ? (
        <p id={helpId} className="text-caption font-normal text-fg-tertiary">
          {help}
        </p>
      ) : null}
    </div>
  );
}

export function SearchInput({
  value,
  onChange,
  placeholder,
  className,
  inputRef,
}: {
  value: string;
  onChange: (v: string) => void;
  placeholder: string;
  className?: string;
  inputRef?: React.Ref<HTMLInputElement>;
}) {
  return (
    <div className={cn("relative", className)}>
      <Search className="pointer-events-none absolute left-2.5 top-1/2 size-3.5 -translate-y-1/2 text-fg-tertiary" aria-hidden />
      <Input
        ref={inputRef}
        type="search"
        value={value}
        onChange={(e) => onChange(e.target.value)}
        placeholder={placeholder}
        aria-label={placeholder}
        className="appearance-none pl-8 pr-7 [&::-webkit-search-cancel-button]:hidden [&::-webkit-search-decoration]:appearance-none"
      />
      {value && (
        <button
          type="button"
          onClick={() => onChange("")}
          aria-label="Clear search"
          className="absolute right-1.5 top-1/2 flex size-5 -translate-y-1/2 items-center justify-center rounded-sm text-fg-tertiary hover:bg-hover hover:text-fg"
        >
          <X className="size-3.5" />
        </button>
      )}
    </div>
  );
}

export function Checkbox({
  checked,
  onChange,
  label,
  description,
  disabled,
}: {
  checked: boolean;
  onChange: (v: boolean) => void;
  label: React.ReactNode;
  description?: React.ReactNode;
  disabled?: boolean;
}) {
  const id = React.useId();
  return (
    <div className="flex items-start gap-2">
      <input
        id={id}
        type="checkbox"
        checked={checked}
        disabled={disabled}
        onChange={(e) => onChange(e.target.checked)}
        className="mt-0.5 size-4 shrink-0 accent-[var(--accent)] focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-focus"
      />
      <label htmlFor={id} className="text-body text-fg">
        {label}
        {description && <span className="block text-caption font-normal text-fg-tertiary">{description}</span>}
      </label>
    </div>
  );
}

export function Switch({ checked, onChange, label, description }: { checked: boolean; onChange: (v: boolean) => void; label: string; description?: string }) {
  const id = React.useId();
  return (
    <div className="flex items-start justify-between gap-4">
      <label htmlFor={id} className="text-body text-fg">
        {label}
        {description && <span className="block text-caption font-normal text-fg-tertiary">{description}</span>}
      </label>
      <button
        id={id}
        type="button"
        role="switch"
        aria-checked={checked}
        onClick={() => onChange(!checked)}
        className={cn(
          "relative mt-0.5 inline-flex h-4 w-7 shrink-0 items-center rounded-pill border transition-colors duration-[80ms] focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-focus",
          checked ? "border-accent bg-accent" : "border-line-strong bg-inset",
        )}
      >
        <span
          className={cn(
            "block size-3 rounded-pill bg-white shadow-1 transition-transform duration-[80ms]",
            checked ? "translate-x-[13px]" : "translate-x-[1px]",
          )}
        />
      </button>
    </div>
  );
}
