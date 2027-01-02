export interface Reading {
  isVisible: boolean;
  isFirstRead: boolean;
}

export interface Turn {
  asked: string | null;
  asksNow: boolean;
}

export function turnFor(asked: string | null, signs: string | null, { isVisible, isFirstRead }: Reading): Turn {
  if (asked === null) return { asked: signs, asksNow: false };
  const isDue = signs !== null && signs !== asked && isVisible && !isFirstRead;
  return isDue ? { asked: signs, asksNow: true } : { asked, asksNow: false };
}
