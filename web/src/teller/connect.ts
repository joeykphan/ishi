import type { LinkEnrollmentRequest } from "../api/generated";

export type BankConnector = {
  open: () => Promise<LinkEnrollmentRequest | null>;
};

type TellerConnectInstance = { open: () => void };
type TellerConnectGlobal = {
  setup: (options: {
    applicationId: string;
    environment: string;
    products: string[];
    selectAccount: "disabled" | "single" | "multiple";
    onSuccess: (enrollment: unknown) => void;
    onExit: () => void;
  }) => TellerConnectInstance;
};

declare global {
  interface Window {
    TellerConnect?: TellerConnectGlobal;
  }
}

const SCRIPT_URL = "https://cdn.teller.io/connect/connect.js";
let scriptPromise: Promise<TellerConnectGlobal> | null = null;

function loadTeller(): Promise<TellerConnectGlobal> {
  scriptPromise ??= new Promise((resolve, reject) => {
    const script = document.createElement("script");
    script.src = SCRIPT_URL;
    script.async = true;
    script.onload = () => {
      if (window.TellerConnect) resolve(window.TellerConnect);
      else reject(new Error("Teller Connect loaded but did not register itself."));
    };
    script.onerror = () => {
      scriptPromise = null;
      reject(new Error("Couldn't load Teller Connect. Check your connection and try again."));
    };
    document.head.append(script);
  });
  return scriptPromise;
}

function field(value: unknown, key: string): unknown {
  return typeof value === "object" && value !== null ? (Reflect.get(value, key) as unknown) : undefined;
}

export function parseTellerEnrollment(payload: unknown): LinkEnrollmentRequest {
  const accessToken = field(payload, "accessToken");
  const enrollment = field(payload, "enrollment");
  const enrollmentId = field(enrollment, "id");
  const institution = field(field(enrollment, "institution"), "name");
  if (typeof accessToken !== "string" || typeof enrollmentId !== "string") {
    throw new Error("Teller Connect returned an enrollment without an access token.");
  }
  return {
    access_token: accessToken,
    enrollment_id: enrollmentId,
    institution: typeof institution === "string" ? institution : "Bank",
  };
}

function tellerConnector({
  applicationId,
  environment,
}: {
  applicationId: string;
  environment: string;
}): BankConnector {
  return {
    open: async () => {
      if (applicationId === "") {
        throw new Error("Teller isn't configured. Set VITE_TELLER_APP_ID and restart the app.");
      }
      const teller = await loadTeller();
      return new Promise((resolve, reject) => {
        teller
          .setup({
            applicationId,
            environment,
            products: ["transactions", "balance"],
            selectAccount: "multiple",
            onSuccess: (payload) => {
              try {
                resolve(parseTellerEnrollment(payload));
              } catch (error) {
                reject(error instanceof Error ? error : new Error(String(error)));
              }
            },
            onExit: () => {
              resolve(null);
            },
          })
          .open();
      });
    },
  };
}

function fakeConnector(token: string): BankConnector {
  return {
    open: () =>
      Promise.resolve({
        access_token: token,
        enrollment_id: `enr_fake_${token}`,
        institution: "Fake Bank",
      }),
  };
}

export function createBankConnector(env: ImportMetaEnv = import.meta.env): BankConnector {
  if (env.VITE_TELLER_CONNECT === "fake") {
    return fakeConnector(env.VITE_FAKE_TELLER_TOKEN ?? "test_token_fake");
  }
  return tellerConnector({
    applicationId: env.VITE_TELLER_APP_ID ?? "",
    environment: env.VITE_TELLER_ENV ?? "sandbox",
  });
}
