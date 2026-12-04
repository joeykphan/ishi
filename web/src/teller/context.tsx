import { createContext, use } from "react";
import { createBankConnector, type BankConnector } from "./connect";

export const BankConnectorContext = createContext<BankConnector>(createBankConnector());

export function useBankConnector(): BankConnector {
  return use(BankConnectorContext);
}
