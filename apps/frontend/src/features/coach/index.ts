export { COACH_API_KEY, createCoachApi } from './api';
export type { CoachApi, ListConversationsParams, StreamCoachMessageOptions } from './api';
export { useCoachStore } from './store/coach.store';
export type { CoachContextHandoff } from './store/coach.store';
export { default as CoachComposer } from './components/CoachComposer.vue';
export { default as CoachConversationList } from './components/CoachConversationList.vue';
export { default as CoachFormCueCard } from './components/CoachFormCueCard.vue';
export { default as CoachHistoryChip } from './components/CoachHistoryChip.vue';
export { default as CoachInlineProposalCard } from './components/CoachInlineProposalCard.vue';
export { default as CoachMessageBubble } from './components/CoachMessageBubble.vue';
export { default as CoachPanel } from './components/CoachPanel.vue';
export { default as CoachToolCallPill } from './components/CoachToolCallPill.vue';
export {
  DEFAULT_QUICK_PROMPTS,
  MULTI_YEAR_QUICK_PROMPT,
  buildCoachHistoryChipModel,
  buildCoachQuickPrompts,
} from './components/coachHistoryHelpers';
export { YOUTUBE_SEARCH_PREFIX, isSafeYoutubeSearchUrl, sanitizeYoutubeSearchUrl } from './types';
export type {
  AcceptCoachProposalRequest,
  AcceptCoachProposalResponse,
  CoachFormCue,
  CoachIntent,
  CoachMessage,
  CoachSseEvent,
  CoachToolCall,
  CoachUsage,
  ConversationDetailResponse,
  ConversationListResponse,
  ConversationSummary,
  CreateConversationRequest,
  DecisionLayer,
  DismissCoachProposalRequest,
  DismissCoachProposalResponse,
  MessageRole,
  PlanPriority,
  ProposalDiffItem,
  ProposalDiffOp,
  ProposalDiffSnapshot,
  ProposalResponse,
  ProposalRiskScores,
  ProposalStatus,
  ProposalTrigger,
  RecommendedAction,
  SendCoachMessageRequest,
  SseDeltaPayload,
  SseDonePayload,
  SseErrorPayload,
  SseFormCuePayload,
  SseMetaPayload,
  SseProposalCardPayload,
  SseToolCallPayload,
  ToolCallStatus,
  UpdateConversationRequest,
} from './types';
