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
