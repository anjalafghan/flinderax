import { loginToKeep } from "@/session";
import { useMutation } from "@tanstack/react-query";
import { useNavigate } from "react-router-dom";
import { useState } from "react";
import { Eye, EyeOff } from "lucide-react";
import { motion, useReducedMotion } from "motion/react";

import { toast } from "@/components/ui/toast";
import { Button } from "@/components/ui/button";
import { ModeToggle } from "@/components/ui/mode-toggle";
import { JoyMark } from "@/components/layout/JoyMark";
import api from "@/services/api";
import { useAuth } from "@/context/AuthContext";
import { cn } from "@/utils/cn";

/** A field that is a row in an inset group: no box of its own, the group draws the shape. */
const ROW_INPUT =
  "block h-[50px] w-full border-0 bg-transparent px-4 text-[17px] text-foreground placeholder:text-muted-foreground/70 focus:outline-none focus-visible:outline-none";

/** One labelled row of the sign-in group. The label is visible for everyone, not just a placeholder. */
function Row({ id, label, children }: { id: string; label: string; children: React.ReactNode }) {
  return (
    <div className="relative grid grid-cols-[7.5rem_1fr] items-center pl-4 [&+&]:shadow-[inset_16px_0.5px_0_hsl(var(--card)),inset_0_0.5px_0_hsl(var(--separator))]">
      <label htmlFor={id} className="text-[17px] text-foreground">
        {label}
      </label>
      <div className="-ml-4">{children}</div>
    </div>
  );
}

// The API rejects with an Error whose message is the server's text (see services/api.ts).
const errorMessage = (error: unknown, fallback: string) =>
  error instanceof Error && error.message ? error.message : fallback;

/** A password field with a show/hide eye, so a phone keyboard typo can be checked before submitting. */
function PasswordInput({
  shown,
  onToggle,
  ...props
}: React.InputHTMLAttributes<HTMLInputElement> & {
  shown: boolean;
  onToggle: () => void;
}) {
  return (
    <div className="relative">
      <input {...props} type={shown ? "text" : "password"} className={cn(ROW_INPUT, "pr-12")} />
      <button
        type="button"
        onClick={onToggle}
        aria-label={shown ? "Hide password" : "Show password"}
        aria-pressed={shown}
        className="absolute right-1 top-1/2 inline-flex h-11 w-11 -translate-y-1/2 items-center justify-center rounded-full text-muted-foreground hover:text-foreground"
      >
        {shown ? (
          <EyeOff className="h-4 w-4" aria-hidden />
        ) : (
          <Eye className="h-4 w-4" aria-hidden />
        )}
      </button>
    </div>
  );
}

export default function AuthPage() {
  const navigate = useNavigate();
  const { login } = useAuth();

  // Login State
  const [loginUser, setLoginUser] = useState("");
  const [loginPass, setLoginPass] = useState("");

  // Register State
  const [regUser, setRegUser] = useState("");
  const [regPass, setRegPass] = useState("");
  const [regCode, setRegCode] = useState("");

  const [showPass, setShowPass] = useState(false);
  const [tab, setTab] = useState<"login" | "register">("login");

  const signIn = async (user: string, pass: string) => {
    const res = await api.post<{
      access_token: string;
      expires_at: number;
      cookie?: boolean;
    }>("/api/common/login", {
      user_name: user,
      user_password: pass,
    });
    return res.data;
  };
  const finishSignIn = (
    data: Awaited<ReturnType<typeof signIn>>,
    welcome: string,
  ) => {
    toast.success(welcome, { duration: 1200 });
    const kept = loginToKeep(data);
    login(kept.token, kept.expiresAt);
    navigate("/");
  };

  const loginMutation = useMutation({
    mutationFn: () => signIn(loginUser, loginPass),
    onSuccess: (data) => finishSignIn(data, "Welcome back"),
    onError: (error) => {
      toast.error(
        errorMessage(error, "Login failed. Please check your credentials."),
      );
    },
  });

  const registerMutation = useMutation({
    // Creating an account signs you straight in: no second form, no retyping the password.
    mutationFn: async () => {
      await api.post<unknown>("/api/common/register", {
        user_name: regUser,
        user_password: regPass,
        signup_code: regCode,
      });
      try {
        return await signIn(regUser, regPass);
      } catch {
        return null;
      }
    },
    onSuccess: (data) => {
      if (data) return finishSignIn(data, "Welcome to joy");
      // The account exists but the automatic sign-in failed: land on Login with the name filled in.
      toast.success("Account created. Sign in to continue.");
      setLoginUser(regUser);
      setRegPass("");
      setRegCode("");
      setTab("login");
    },
    onError: (error) => {
      toast.error(
        errorMessage(error, "Registration failed. Please try again."),
      );
    },
  });

  const handleLogin = (e: React.FormEvent) => {
    e.preventDefault();
    if (!loginUser || !loginPass) {
      toast.error("Enter your username and password.");
      return;
    }
    loginMutation.mutate();
  };

  const handleRegister = (e: React.FormEvent) => {
    e.preventDefault();
    if (!regUser || !regPass) {
      toast.error("Choose a username and a password.");
      return;
    }
    registerMutation.mutate();
  };

  const still = useReducedMotion();
  const login_ = tab === "login";
  const busy = login_ ? loginMutation.isPending : registerMutation.isPending;

  return (
    <div className="relative flex min-h-[100dvh] flex-col items-center justify-center px-4 py-12 text-foreground">
      <div className="absolute right-4 top-[max(1rem,env(safe-area-inset-top))]">
        <ModeToggle />
      </div>
      <motion.div
        initial={still ? false : { opacity: 0, y: 12 }}
        animate={{ opacity: 1, y: 0 }}
        transition={{ duration: 0.45, ease: [0.22, 1, 0.36, 1] }}
        className="w-full max-w-[380px]"
      >
        <div className="mb-8 flex flex-col items-center text-center">
          <JoyMark className="h-[72px] w-[72px] rounded-xl" />
          <h1 className="large-title mt-5">{login_ ? "Sign in to joy" : "Create your account"}</h1>
          <p className="mt-2 max-w-[30ch] text-[17px] leading-[22px] text-muted-foreground">
            {login_
              ? "Your money and your dates, in one place."
              : "Your money and your dates, ready in a minute. You need a sign-up code from whoever runs joy."}
          </p>
        </div>

        {login_ ? (
          <form onSubmit={handleLogin} className="flex flex-col gap-5">
            <div className="glass overflow-hidden rounded-2xl">
              <Row id="username" label="Username">
                <input
                  id="username"
                  className={ROW_INPUT}
                  autoComplete="username"
                  autoCapitalize="none"
                  autoCorrect="off"
                  spellCheck={false}
                  placeholder="Required"
                  value={loginUser}
                  onChange={(e) => setLoginUser(e.target.value)}
                />
              </Row>
              <Row id="password" label="Password">
                <PasswordInput
                  id="password"
                  autoComplete="current-password"
                  placeholder="Required"
                  value={loginPass}
                  onChange={(e) => setLoginPass(e.target.value)}
                  shown={showPass}
                  onToggle={() => setShowPass((v) => !v)}
                />
              </Row>
            </div>
            <Button type="submit" size="lg" disabled={busy} className="w-full">
              {loginMutation.isPending ? "Signing in…" : "Sign in"}
            </Button>
          </form>
        ) : (
          <form onSubmit={handleRegister} className="flex flex-col gap-5">
            <div className="glass overflow-hidden rounded-2xl">
              <Row id="reg-username" label="Username">
                <input
                  id="reg-username"
                  className={ROW_INPUT}
                  autoComplete="username"
                  autoCapitalize="none"
                  autoCorrect="off"
                  spellCheck={false}
                  placeholder="Choose one"
                  value={regUser}
                  onChange={(e) => setRegUser(e.target.value)}
                />
              </Row>
              <Row id="reg-code" label="Sign-up code">
                <input
                  id="reg-code"
                  className={ROW_INPUT}
                  autoComplete="off"
                  autoCapitalize="none"
                  placeholder="Required"
                  value={regCode}
                  onChange={(e) => setRegCode(e.target.value)}
                />
              </Row>
              <Row id="reg-password" label="Password">
                <PasswordInput
                  id="reg-password"
                  autoComplete="new-password"
                  placeholder="Create one"
                  value={regPass}
                  onChange={(e) => setRegPass(e.target.value)}
                  shown={showPass}
                  onToggle={() => setShowPass((v) => !v)}
                />
              </Row>
            </div>
            <Button type="submit" size="lg" disabled={busy} className="w-full">
              {registerMutation.isPending ? "Creating your account…" : "Create account"}
            </Button>
          </form>
        )}

        <p className="mt-6 text-center text-[15px] text-muted-foreground">
          {login_ ? "New to joy? " : "Already have an account? "}
          <button
            type="button"
            onClick={() => setTab(login_ ? "register" : "login")}
            className="font-medium text-tint hover:underline"
          >
            {login_ ? "Create an account" : "Sign in"}
          </button>
        </p>
      </motion.div>
    </div>
  );
}
