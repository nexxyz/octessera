export type GridTile = { x: number; y: number };

export type GridDomain = {
  width: number;
  height: number;
  toLogicalTile(inputTile: GridTile): GridTile;
  toDisplayTile(logicalTile: GridTile): GridTile;
  toDisplayIndex(logicalTile: GridTile): number;
};

export function createGridDomain(width: number, height: number): GridDomain {
  const clampX = (x: number) => clampInt(x, 0, width - 1);
  const clampY = (y: number) => clampInt(y, 0, height - 1);

  const toLogicalTile = (inputTile: GridTile): GridTile => ({
    x: clampX(inputTile.x),
    y: clampY((height - 1) - inputTile.y)
  });

  const toDisplayTile = (logicalTile: GridTile): GridTile => ({
    x: clampX(logicalTile.x),
    y: clampY((height - 1) - logicalTile.y)
  });

  const toDisplayIndex = (logicalTile: GridTile): number => {
    const display = toDisplayTile(logicalTile);
    return display.y * width + display.x;
  };

  return { width, height, toLogicalTile, toDisplayTile, toDisplayIndex };
}

function clampInt(value: number, min: number, max: number): number {
  const n = Math.floor(value);
  return Math.max(min, Math.min(max, n));
}
