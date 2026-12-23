export const GAMES_PAGE_REGION_ID = "games-page";
export const GAMES_LIST_REGION_ID = "games-list";
export const GAMES_ACTIONS_REGION_ID = "games-actions";
export const GAMES_SEARCH_INPUT_ID = "games-search-input";
export const GAMES_ADD_BUTTON_ID = "games-add-button";
export const GAMES_PLAY_BUTTON_ID = "games-play-button";
export const GAMES_OPTIONS_BUTTON_ID = "games-options-button";

const LIST_ITEM_PREFIX = "games-list-item:";

export const getGamesListItemId = (gameId: string) =>
  `${LIST_ITEM_PREFIX}${gameId}`;

/** Jogo do item em foco, ou null quando o foco está em outro lugar. */
export const getGameIdFromListItemId = (focusId: string | null) =>
  focusId?.startsWith(LIST_ITEM_PREFIX)
    ? focusId.slice(LIST_ITEM_PREFIX.length)
    : null;
