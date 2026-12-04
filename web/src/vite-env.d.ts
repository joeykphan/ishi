/// <reference types="vite/client" />

interface ImportMetaEnv {
  readonly VITE_API_MOCK?: string;
  readonly VITE_TELLER_APP_ID?: string;
  readonly VITE_TELLER_ENV?: string;
  readonly VITE_TELLER_CONNECT?: string;
  readonly VITE_FAKE_TELLER_TOKEN?: string;
}

interface ImportMeta {
  readonly env: ImportMetaEnv;
}
