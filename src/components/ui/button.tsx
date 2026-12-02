import * as React from "react";
import { cva, type VariantProps } from "class-variance-authority";
import { Loader2 } from "lucide-react";
import { cn } from "@/lib/cn";

const buttonVariants = cva(
  "inline-flex shrink-0 select-none items-center justify-center gap-1.5 whitespace-nowrap font-medium transition-colors duration-[140ms] ease-standard disabled:pointer-events-none disabled:text-fg-disabled focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-focus [&_svg]:shrink-0",
  {
    variants: {
      variant: {
        primary: "bg-accent text-accent-fg hover:bg-accent-hover active:bg-accent-active disabled:bg-inset",
        secondary:
          "border border-line bg-surface text-fg shadow-1 hover:border-line-strong active:bg-pressed dark:shadow-none disabled:shadow-none",
        ghost: "text-fg-secondary hover:bg-hover hover:text-fg active:bg-pressed",
        destructive: "bg-danger-solid text-white hover:brightness-[.92] active:brightness-[.85] disabled:bg-inset",
        "destructive-ghost": "text-danger-fg hover:bg-danger-bg",
        link: "h-auto px-0 text-accent-text underline-offset-2 hover:underline [cursor:pointer]",
      },
      size: {
        sm: "h-7 rounded-sm px-2.5 text-callout [&_svg]:size-3.5",
        md: "h-8 rounded-md px-3 text-callout [&_svg]:size-4",
        lg: "h-10 rounded-md px-4 text-body-lg [&_svg]:size-[18px]",
        "icon-sm": "size-7 rounded-md [&_svg]:size-4",
        icon: "size-8 rounded-md [&_svg]:size-4",
        "icon-lg": "size-10 rounded-md [&_svg]:size-[18px]",
      },
    },
    compoundVariants: [{ variant: "link", size: ["sm", "md", "lg"], className: "h-auto px-0" }],
    defaultVariants: { variant: "secondary", size: "md" },
  },
);

export interface ButtonProps extends React.ButtonHTMLAttributes<HTMLButtonElement>, VariantProps<typeof buttonVariants> {
  loading?: boolean;
  icon?: React.ReactNode;
  /** Forward-navigation buttons put the arrow after the label. */
  iconPosition?: "start" | "end";
}

export const Button = React.forwardRef<HTMLButtonElement, ButtonProps>(
  ({ className, variant, size, loading, icon, iconPosition = "start", children, disabled, type = "button", ...props }, ref) => (
    <button
      ref={ref}
      type={type}
      className={cn(buttonVariants({ variant, size }), className)}
      disabled={disabled || loading}
      aria-busy={loading || undefined}
      {...props}
    >
      {loading ? <Loader2 className="animate-spin motion-reduce:animate-none" aria-hidden /> : iconPosition === "start" ? icon : null}
      {children}
      {!loading && iconPosition === "end" ? icon : null}
    </button>
  ),
);
Button.displayName = "Button";

export function Kbd({ children, className }: { children: React.ReactNode; className?: string }) {
  return (
    <kbd className={cn("rounded-xs bg-inset px-1 py-0.5 font-mono text-micro font-medium text-fg-secondary", className)}>{children}</kbd>
  );
}

export { buttonVariants };
