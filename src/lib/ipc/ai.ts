import { listen } from "@tauri-apps/api/event";
import { call } from "./client";

/** Mirrors `src-tauri/src/services/{ai_connection,ai_context,tutor,inventory}.rs`. */
export type AiConnectionStatus = "not_connected" | "connected" | "needs_reauth" | "not_eligible" | "usage_limited" | "error";

export interface ModelInfo {
  slug: string;
  displayName: string;
}

export interface AiStatus {
  activeProvider: "chatgpt_plan" | "mock";
  status: AiConnectionStatus;
  statusDetail: string | null;
  email: string | null;
  planUsageEnabled: boolean;
  model: string | null;
  models: ModelInfo[];
  structuredOutput: "unknown" | "supported" | "unsupported";
  welcomeShown: boolean;
  connectedAt: number | null;
  isDemo: boolean;
}

export interface PreviewItem {
  label: string;
  documentName: string;
  pageLabel: string;
  examinable: boolean;
  chars: number;
}

export interface ContextPreview {
  courseLabel: string;
  policy: "strict" | "exam_only" | "general";
  items: PreviewItem[];
  totalChars: number;
  includesCourseInstructions: boolean;
  includesTopicHistory: boolean;
  notes: string[];
}

export type AiPurpose = "tutor" | "inventory" | "questions" | "grading" | "cheatsheet" | "tasks";

export interface Conversation {
  id: string;
  courseId: string;
  chapterId: string | null;
  title: string;
  createdAt: number;
  updatedAt: number;
  messageCount: number;
}

export interface MessageSource {
  label: string;
  chunkId: string;
  documentVersionId: string;
  documentId: string;
  documentName: string;
  pageIndex: number;
  pageLabel: string;
  examinable: boolean;
}

export interface Message {
  id: string;
  conversationId: string;
  role: "user" | "assistant";
  content: string;
  state: "complete" | "streaming" | "interrupted" | "failed";
  sources: MessageSource[];
  provider: string | null;
  model: string | null;
  isDemo: boolean;
  errorCode: string | null;
  createdAt: number;
}

export interface SendResult {
  userMessage: Message;
  assistantMessage: Message;
}

export interface ProposalOutcome {
  created: number;
  rejected: number;
  isDemo: boolean;
  provider: string;
}

export const MANAGE_USAGE_URL = "https://chatgpt.com/settings/usage";

export const aiApi = {
  status: () => call<AiStatus>("ai_status"),
  connect: () => call<AiStatus>("ai_connect"),
  cancelConnect: () => call<void>("ai_connect_cancel"),
  disconnect: () => call<AiStatus>("ai_disconnect"),
  refreshModels: () => call<AiStatus>("ai_refresh_models"),
  setModel: (slug: string) => call<AiStatus>("ai_set_model", { slug }),
  markWelcomeShown: () => call<void>("ai_mark_welcome_shown"),
  cancel: (requestId: string) => call<boolean>("ai_cancel", { requestId }),
  preview: (courseId: string, purpose: AiPurpose, opts?: { chapterId?: string | null; query?: string | null }) =>
    call<ContextPreview>("ai_context_preview", { courseId, purpose, chapterId: opts?.chapterId ?? null, query: opts?.query ?? null }),
  proposeInventory: (courseId: string, chapterId: string | null, requestId: string) =>
    call<ProposalOutcome>("inventory_propose", { courseId, chapterId, requestId }),
};

export const tutorApi = {
  conversations: (courseId: string) => call<Conversation[]>("conversation_list", { courseId }),
  create: (courseId: string, chapterId: string | null) => call<Conversation>("conversation_create", { courseId, chapterId }),
  rename: (id: string, title: string) => call<void>("conversation_rename", { id, title }),
  archive: (id: string) => call<void>("conversation_archive", { id }),
  messages: (conversationId: string) => call<Message[]>("message_list", { conversationId }),
  /** Sends and resolves when the reply is complete; `onDelta` receives streamed text. */
  send: async (conversationId: string, text: string, requestId: string, onDelta: (d: string) => void): Promise<SendResult> => {
    const unlisten = await listen<{ delta: string }>(`ai://stream/${requestId}`, (e) => onDelta(e.payload.delta));
    try {
      return await call<SendResult>("tutor_send", { conversationId, text, requestId });
    } finally {
      unlisten();
    }
  },
};

export const aiKeys = {
  status: ["ai-status"] as const,
  conversations: (courseId: string) => ["conversations", courseId] as const,
  messages: (conversationId: string) => ["messages", conversationId] as const,
};
