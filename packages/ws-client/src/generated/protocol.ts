/* eslint-disable */
/* tslint:disable */
// @ts-nocheck
/*
 * ---------------------------------------------------------------
 * ## THIS FILE WAS GENERATED VIA SWAGGER-TYPESCRIPT-API        ##
 * ##                                                           ##
 * ## AUTHOR: acacode                                           ##
 * ## SOURCE: https://github.com/acacode/swagger-typescript-api ##
 * ---------------------------------------------------------------
 */

export type WsAuthRole = "dock" | "widget";

export type QueueStatus =
  | "Pending"
  | "Spinning"
  | "Completed"
  | "Error"
  | "Cancelled";

export type PublicWsServerMessage =
  | {
      entry_id: QueueEntryId;
      slot_id: RouletteSlotId;
      slot_name: string;
      slot_rarity: string;
      type: "spin_started";
      user_name: string;
    }
  | {
      entry_id: QueueEntryId;
      type: "spin_completed";
    }
  | {
      entry_id: QueueEntryId;
      type: "spin_error";
    };

/**
 * @format int32
 * @min 0
 */
export type QueueEntryId = number;

/**
 * @format int32
 * @min 0
 */
export type RouletteSlotId = number;

export type WsServerMessage =
  | {
      type: "auth_ok";
    }
  | {
      type: "auth_err";
    }
  | {
      entry_id: QueueEntryId;
      type: "complete_ok";
    }
  | {
      entry_id: QueueEntryId;
      error: string;
      type: "complete_err";
    }
  | {
      dock: boolean;
      /** @min 0 */
      overlay_count: number;
      type: "presence";
      /** @min 0 */
      widget_count: number;
    }
  | {
      entry: QueueEntryResponse;
      /**
       * @format int64
       * @min 0
       */
      revision: number;
      spin?: null | WsSpinInfo;
      type: "queue_entry";
    }
  | {
      entry_ids: QueueEntryId[];
      /**
       * @format int64
       * @min 0
       */
      revision: number;
      type: "queue_purged";
    }
  | {
      action_id: ActionId;
      platform: PlatformId;
      rule_id: RuleId;
      rule_name: string;
      type: "rule_triggered";
      user_name: string;
    }
  | {
      action_id: ActionId;
      event_id: string;
      outcome: WsActionOutcome;
      platform: PlatformId;
      type: "action_finished";
    }
  | {
      event: WsPlatformEvent;
      event_id: string;
      platform: PlatformId;
      type: "platform_event";
    };

/**
 * @format int32
 * @min 0
 */
export type PlatformId = number;

export type WsPlatformEvent =
  | {
      kind: "chat_message";
      text: string;
      user_name: string;
    }
  | {
      kind: "reward_redemption";
      /** @format int64 */
      reward_cost: number;
      reward_title: string;
      user_name: string;
    };

export type WsActionOutcome =
  | {
      status: "succeeded";
    }
  | {
      error: string;
      status: "failed";
    };

/**
 * @format int32
 * @min 0
 */
export type ActionId = number;

/**
 * @format int32
 * @min 0
 */
export type RuleId = number;

export interface WsSpinInfo {
  slot_id: RouletteSlotId;
  slot_name: string;
  slot_rarity: string;
}

export interface QueueEntryResponse {
  created_at: string;
  id: QueueEntryId;
  platform?: null | PlatformId;
  result_slot_id?: null | RouletteSlotId;
  slot_name?: string | null;
  status: QueueStatus;
  updated_at: string;
  user_id: UserId;
  user_name: string;
}

/**
 * @format int32
 * @min 0
 */
export type UserId = number;

export type WsClientMessage =
  | {
      role: WsAuthRole;
      token: string;
      type: "auth";
    }
  | {
      entry_id: QueueEntryId;
      type: "complete";
    };
