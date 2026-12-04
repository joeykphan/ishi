import {
  QueryClient,
  useInfiniteQuery,
  useMutation,
  useQuery,
  useQueryClient,
  type QueryKey,
} from "@tanstack/react-query";
import { ApiError, api } from "./client";
import type {
  CategoryId,
  CreateCategoryRequest,
  CreateUserRequest,
  LinkEnrollmentRequest,
  LoginRequest,
  Money,
  Month,
  RuleId,
  RuleInput,
  TransactionId,
  TransactionPage,
  TransactionQuery,
  UpdateCategoryRequest,
  UserId,
} from "./generated";

export function createQueryClient(): QueryClient {
  return new QueryClient({
    defaultOptions: {
      queries: {
        staleTime: 30_000,
        retry: (count, error) =>
          !(error instanceof ApiError && error.status >= 400 && error.status < 500) && count < 2,
        refetchOnWindowFocus: false,
      },
    },
  });
}

export const keys = {
  me: ["me"],
  users: ["users"],
  enrollments: ["enrollments"],
  accounts: ["accounts"],
  categories: ["categories"],
  rules: ["rules"],
  transactions: ["transactions"],
  budget: ["budget"],
  dashboard: ["dashboard"],
  rulePreview: ["rule-preview"],
} as const satisfies Record<string, QueryKey>;

export const useMe = () => useQuery({ queryKey: keys.me, queryFn: api.me });
export const useUsers = () => useQuery({ queryKey: keys.users, queryFn: api.users });
export const useEnrollments = () =>
  useQuery({ queryKey: keys.enrollments, queryFn: api.enrollments });
export const useAccounts = () => useQuery({ queryKey: keys.accounts, queryFn: api.accounts });
export const useCategories = () =>
  useQuery({ queryKey: keys.categories, queryFn: api.categories });
export const useRules = () => useQuery({ queryKey: keys.rules, queryFn: api.rules });

export const useBudget = (month: Month) =>
  useQuery({ queryKey: [...keys.budget, month], queryFn: () => api.budget(month) });

export const useDashboard = ({ month, owner }: { month: Month; owner: UserId | undefined }) =>
  useQuery({
    queryKey: [...keys.dashboard, month, owner ?? "both"],
    queryFn: () => api.dashboard({ month, owner }),
    placeholderData: (previous) => previous,
  });

export const useTransactions = (filter: Omit<TransactionQuery, "cursor">) =>
  useQuery({
    queryKey: [...keys.transactions, "page", filter],
    queryFn: () => api.transactions(filter),
  });

export const useTransactionPages = (filter: Omit<TransactionQuery, "cursor">) =>
  useInfiniteQuery({
    queryKey: [...keys.transactions, "infinite", filter],
    queryFn: ({ pageParam }) =>
      api.transactions(pageParam === null ? filter : { ...filter, cursor: pageParam }),
    initialPageParam: null as string | null,
    getNextPageParam: (last: TransactionPage) => last.next_cursor,
    placeholderData: (previous) => previous,
  });

export const useRulePreview = (rule: RuleInput | null) =>
  useQuery({
    queryKey: [...keys.rulePreview, rule],
    queryFn: () => (rule === null ? Promise.resolve([]) : api.previewRule(rule)),
    enabled: rule !== null,
    placeholderData: (previous) => previous,
  });

function useInvalidate() {
  const client = useQueryClient();
  return (...queryKeys: QueryKey[]) =>
    Promise.all(queryKeys.map((queryKey) => client.invalidateQueries({ queryKey })));
}

export function useLogin() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (body: LoginRequest) => api.login(body),
    onSuccess: (me) => {
      client.clear();
      client.setQueryData(keys.me, me);
    },
  });
}

export function useLogout() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: api.logout,
    onSuccess: () => {
      client.clear();
    },
  });
}

export function useCreateUser() {
  const invalidate = useInvalidate();
  return useMutation({
    mutationFn: (body: CreateUserRequest) => api.createUser(body),
    onSuccess: () => invalidate(keys.users),
  });
}

export function useCategorize() {
  const invalidate = useInvalidate();
  return useMutation({
    mutationFn: ({
      id,
      category,
      createRule,
    }: {
      id: TransactionId;
      category: CategoryId;
      createRule: boolean;
    }) => api.updateTransaction(id, { category_id: category, create_rule: createRule }),
    onSuccess: () =>
      invalidate(keys.transactions, keys.dashboard, keys.budget, keys.rules, keys.rulePreview),
  });
}

export function useSetAssigned(month: Month) {
  const client = useQueryClient();
  return useMutation({
    mutationFn: ({ category, assigned }: { category: CategoryId; assigned: Money }) =>
      api.setAssigned({ month, category, assigned }),
    onSuccess: async (budget) => {
      client.setQueryData([...keys.budget, month], budget);
      await client.invalidateQueries({ queryKey: keys.budget });
      await client.invalidateQueries({ queryKey: keys.dashboard });
    },
  });
}

export function useApplySuggestions(month: Month) {
  const client = useQueryClient();
  return useMutation({
    mutationFn: () => api.applySuggestions(month),
    onSuccess: async (budget) => {
      client.setQueryData([...keys.budget, month], budget);
      await client.invalidateQueries({ queryKey: keys.budget });
      await client.invalidateQueries({ queryKey: keys.dashboard });
    },
  });
}

export function useSaveCategory() {
  const invalidate = useInvalidate();
  return useMutation({
    mutationFn: (input: { id: CategoryId; patch: UpdateCategoryRequest } | { id: null; create: CreateCategoryRequest }) =>
      input.id === null ? api.createCategory(input.create) : api.updateCategory(input.id, input.patch),
    onSuccess: () => invalidate(keys.categories, keys.budget, keys.dashboard),
  });
}

export function useSaveRule() {
  const invalidate = useInvalidate();
  return useMutation({
    mutationFn: ({ id, rule }: { id: RuleId | null; rule: RuleInput }) =>
      id === null ? api.createRule(rule) : api.updateRule(id, rule),
    onSuccess: () => invalidate(keys.rules, keys.transactions, keys.dashboard, keys.budget),
  });
}

export function useDeleteRule() {
  const invalidate = useInvalidate();
  return useMutation({
    mutationFn: (id: RuleId) => api.deleteRule(id),
    onSuccess: () => invalidate(keys.rules),
  });
}

export function useLinkEnrollment() {
  const invalidate = useInvalidate();
  return useMutation({
    mutationFn: (body: LinkEnrollmentRequest) => api.createEnrollment(body),
    onSuccess: () => invalidate(keys.enrollments, keys.accounts),
  });
}

export function useSync() {
  const invalidate = useInvalidate();
  return useMutation({
    mutationFn: api.sync,
    onSuccess: () =>
      invalidate(keys.enrollments, keys.accounts, keys.transactions, keys.dashboard, keys.budget),
  });
}
