import type { ReactNode } from "react";
import {
  CalendarClock,
  CreditCard,
  HeartPulse,
  Landmark,
  LineChart,
  Lock,
  PiggyBank,
  ReceiptText,
  Sprout,
  Star,
  Target,
  Users,
  Wallet,
  type LucideIcon,
} from "lucide-react";

import { cn } from "@/utils/cn";

/**
 * A Bento card's icon: the icon in a round, raised, hairline tile. Monochrome, as docs/design.md
 * asks (colour only in data); `color` is kept so callers need not change. The card sizes it.
 */
function Squircle({ icon: Icon, className }: { icon: LucideIcon; color?: string; className?: string }) {
  return (
    <span aria-hidden className={cn(className, "grid place-items-center rounded-pill border border-separator bg-raised text-foreground")}>
      <Icon className="h-5 w-5" strokeWidth={1.9} />
    </span>
  );
}

type IconProps = { className?: string };
export const MoneyIcon = (p: IconProps) => <Squircle icon={LineChart} color="hsl(var(--sys-green))" {...p} />;
export const PeopleIcon = (p: IconProps) => <Squircle icon={Users} color="hsl(var(--sys-pink))" {...p} />;
export const HealthIcon = (p: IconProps) => <Squircle icon={HeartPulse} color="hsl(var(--sys-orange))" {...p} />;
export const GrowthIcon = (p: IconProps) => <Squircle icon={Sprout} color="hsl(var(--sys-blue))" {...p} />;
export const CardsIcon = (p: IconProps) => <Squircle icon={CreditCard} color="hsl(var(--sys-indigo))" {...p} />;
export const SpendIcon = (p: IconProps) => <Squircle icon={Wallet} color="hsl(var(--tint))" {...p} />;
export const LockedIcon = (p: IconProps) => <Squircle icon={Lock} color="hsl(var(--sys-purple))" {...p} />;
export const GoalsIcon = (p: IconProps) => <Squircle icon={Target} color="hsl(var(--sys-orange))" {...p} />;
export const SavingsIcon = (p: IconProps) => <Squircle icon={PiggyBank} color="hsl(var(--sys-pink))" {...p} />;
export const BankIcon = (p: IconProps) => <Squircle icon={Landmark} color="hsl(var(--sys-blue))" {...p} />;
export const NextIcon = (p: IconProps) => <Squircle icon={CalendarClock} color="hsl(var(--sys-green))" {...p} />;
export const RewardIcon = (p: IconProps) => <Squircle icon={Star} color="hsl(var(--wheat))" {...p} />;
export const BillIcon = (p: IconProps) => <Squircle icon={ReceiptText} color="hsl(var(--sys-orange))" {...p} />;

/** Where a card's drawing sits: the top-right corner, clear of the words. */
export function Art({ children }: { children: ReactNode }) {
  return <div className="absolute right-4 top-4">{children}</div>;
}
