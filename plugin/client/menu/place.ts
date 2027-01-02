export interface Point {
  x: number;
  y: number;
}

export interface Size {
  width: number;
  height: number;
}

const MARGIN = 8;

export function fittedIn(screen: Size, { width, height }: Size): Size {
  return { width, height: Math.min(height, screen.height - 2 * MARGIN) };
}

export function placedAt({ x, y }: Point, menu: Size, screen: Size): { left: number; top: number } {
  const isTooLow = y + menu.height + MARGIN > screen.height;
  return { left: within(x, menu.width, screen.width), top: within(isTooLow ? y - menu.height : y, menu.height, screen.height) };
}

function within(start: number, length: number, available: number): number {
  return Math.max(MARGIN, Math.min(start, available - length - MARGIN));
}
