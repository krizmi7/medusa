export type StoneRevealStatus = "active" | "paused" | "extracting" | "error";

type Canvas2D = CanvasRenderingContext2D;

export interface StoneScene {
  width: number;
  height: number;
  color: HTMLCanvasElement;
  stone: HTMLCanvasElement;
}

interface Chip {
  x: number;
  y: number;
  vx: number;
  vy: number;
  size: number;
  spin: number;
  life: number;
  isSpark: boolean;
}

const SNAKE_TONES: Record<
  StoneRevealStatus,
  { body: string; scales: string; glow: string }
> = {
  active: { body: "#0f5c43", scales: "#2fd39a", glow: "47, 211, 154" },
  extracting: { body: "#6b4a12", scales: "#f2b84b", glow: "242, 184, 75" },
  paused: { body: "#39423e", scales: "#82918b", glow: "130, 145, 139" },
  error: { body: "#5e1f2a", scales: "#f0566a", glow: "240, 86, 106" },
};

/** Sorteio com semente: as rachaduras ficam no mesmo lugar toda vez que a tela abre. */
function createRandom(seed: number) {
  let state = seed;
  return () => {
    state = (state * 1664525 + 1013904223) % 4294967296;
    return state / 4294967296;
  };
}

function createLayer(width: number, height: number) {
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  return { canvas, context: canvas.getContext("2d")! };
}

function drawCover(
  context: Canvas2D,
  image: HTMLImageElement,
  width: number,
  height: number
) {
  const scale = Math.max(
    width / image.naturalWidth,
    height / image.naturalHeight
  );
  const w = image.naturalWidth * scale;
  const h = image.naturalHeight * scale;

  context.drawImage(image, (width - w) / 2, (height - h) * 0.35, w, h);
}

function drawCracks(context: Canvas2D, width: number, height: number) {
  const random = createRandom(7);

  for (let crack = 0; crack < 15; crack += 1) {
    const path = new Path2D();
    let x = random() * width;
    let y = random() * height * 0.3;
    let angle = Math.PI / 2 + (random() - 0.5) * 1.6;
    path.moveTo(x, y);

    for (let step = 0; step < 9 + random() * 12; step += 1) {
      angle += (random() - 0.5) * 1.1;
      const length = height * (0.02 + random() * 0.05);
      x += Math.cos(angle) * length;
      y += Math.sin(angle) * length;
      path.lineTo(x, y);
    }

    const thickness = 0.8 + random() * 1.8;
    context.lineJoin = "bevel";
    context.lineWidth = thickness;
    context.strokeStyle = "rgba(0, 0, 0, 0.6)";
    context.stroke(path);
    context.save();
    context.translate(1.2, 1.2);
    context.lineWidth = thickness * 0.5;
    context.strokeStyle = "rgba(255, 255, 255, 0.16)";
    context.stroke(path);
    context.restore();
  }
}

/** As duas versões da arte, prontas uma vez só: a colorida e a petrificada. */
export function createStoneScene(
  image: HTMLImageElement | null,
  width: number,
  height: number
): StoneScene {
  const color = createLayer(width, height);
  const stone = createLayer(width, height);

  if (image) {
    drawCover(color.context, image, width, height);
    stone.context.filter = "grayscale(1) contrast(0.82) brightness(0.6)";
    drawCover(stone.context, image, width, height);
    stone.context.filter = "none";
  } else {
    const fill = color.context.createLinearGradient(0, 0, width, height);
    fill.addColorStop(0, "#0f5c43");
    fill.addColorStop(1, "#13211c");
    color.context.fillStyle = fill;
    color.context.fillRect(0, 0, width, height);
    stone.context.fillStyle = "#2a302d";
    stone.context.fillRect(0, 0, width, height);
  }

  stone.context.fillStyle = "rgba(120, 130, 126, 0.12)";
  stone.context.fillRect(0, 0, width, height);
  drawCracks(stone.context, width, height);

  return { width, height, color: color.canvas, stone: stone.canvas };
}

export class StoneRevealPainter {
  private chips: Chip[] = [];

  constructor(
    private readonly context: Canvas2D,
    private readonly scene: StoneScene
  ) {}

  private getEdge(progress: number, y: number, time: number) {
    const { width, height } = this.scene;
    // Perto de 0% e de 100% a serpente fica quase reta, para não sair da tela.
    const room = Math.min(1, progress * 14, (1 - progress) * 14);
    const wave = width * (0.006 + 0.012 * room);
    const turn = y / height;
    const base = width * (0.012 + progress * 0.976);

    return (
      base +
      Math.sin(turn * 9 + time * 1.1) * wave +
      Math.sin(turn * 21 - time * 0.7) * wave * 0.32
    );
  }

  private createEdgePath(
    progress: number,
    time: number,
    from: number,
    to: number
  ) {
    const path = new Path2D();
    path.moveTo(this.getEdge(progress, from, time), from);
    for (let y = from + 6; y <= to + 6; y += 6) {
      path.lineTo(this.getEdge(progress, y, time), y);
    }
    return path;
  }

  private moveChips(
    progress: number,
    time: number,
    delta: number,
    isMoving: boolean
  ) {
    const { height } = this.scene;

    if (isMoving && this.chips.length < 46 && Math.random() < delta * 26) {
      const y = Math.random() * height;
      const isSpark = Math.random() < 0.45;

      this.chips.push({
        x: this.getEdge(progress, y, time),
        y,
        vx: (isSpark ? -20 : 26) + Math.random() * 44,
        vy: isSpark ? -20 - Math.random() * 40 : -30 + Math.random() * 20,
        size: isSpark ? 1 + Math.random() * 1.6 : 2 + Math.random() * 4.5,
        spin: Math.random() * 6,
        life: 1,
        isSpark,
      });
    }

    for (const chip of this.chips) {
      chip.x += chip.vx * delta;
      chip.y += chip.vy * delta;
      if (!chip.isSpark) chip.vy += 190 * delta;
      chip.spin += delta * 4;
      chip.life -= delta * (chip.isSpark ? 0.6 : 0.8);
    }

    this.chips = this.chips.filter(
      (chip) => chip.life > 0 && chip.y < height + 10
    );
  }

  private drawChips(glow: string) {
    const { context } = this;

    for (const chip of this.chips) {
      context.save();
      context.globalAlpha = Math.max(0, chip.life);
      context.translate(chip.x, chip.y);
      if (chip.isSpark) {
        context.fillStyle = `rgb(${glow})`;
        context.beginPath();
        context.arc(0, 0, chip.size, 0, Math.PI * 2);
        context.fill();
      } else {
        context.rotate(chip.spin);
        context.fillStyle = "#87918d";
        context.beginPath();
        context.moveTo(-chip.size, chip.size * 0.6);
        context.lineTo(0, -chip.size);
        context.lineTo(chip.size, chip.size * 0.4);
        context.fill();
      }
      context.restore();
    }
  }

  private drawSnake(
    progress: number,
    time: number,
    status: StoneRevealStatus,
    unit: number
  ) {
    const { context } = this;
    const { height } = this.scene;
    const tone = SNAKE_TONES[status];
    const headY = height * (0.3 + Math.sin(time * 0.5) * 0.03);
    const body = this.createEdgePath(progress, time, headY, height);

    context.save();
    context.lineCap = "round";
    context.lineJoin = "round";

    // Corpo: sombra, pele e as escamas, que andam como se ela rastejasse.
    context.strokeStyle = "rgba(0, 0, 0, 0.45)";
    context.lineWidth = 19 * unit;
    context.stroke(body);
    context.strokeStyle = tone.body;
    context.lineWidth = 14 * unit;
    context.stroke(body);
    context.lineCap = "butt";
    context.strokeStyle = tone.scales;
    context.lineWidth = 9 * unit;
    context.setLineDash([5 * unit, 6 * unit]);
    context.lineDashOffset = time * 26 * unit;
    context.stroke(body);
    context.setLineDash([]);

    // Cabeça, na direção do corpo.
    const headX = this.getEdge(progress, headY, time);
    const neckX = this.getEdge(progress, headY + 14 * unit, time);
    context.translate(headX, headY);
    context.rotate(Math.atan2(headX - neckX, 14 * unit));

    if (status === "active" && time % 2.6 < 0.5) {
      context.strokeStyle = "#f0566a";
      context.lineWidth = 2 * unit;
      context.beginPath();
      context.moveTo(0, -18 * unit);
      context.lineTo(0, -29 * unit);
      context.lineTo(-4 * unit, -35 * unit);
      context.moveTo(0, -29 * unit);
      context.lineTo(4 * unit, -35 * unit);
      context.stroke();
    }

    context.fillStyle = tone.scales;
    context.beginPath();
    context.moveTo(0, -21 * unit);
    context.bezierCurveTo(
      13 * unit,
      -17 * unit,
      14 * unit,
      2 * unit,
      6 * unit,
      9 * unit
    );
    context.lineTo(-6 * unit, 9 * unit);
    context.bezierCurveTo(
      -14 * unit,
      2 * unit,
      -13 * unit,
      -17 * unit,
      0,
      -21 * unit
    );
    context.fill();
    context.fillStyle = "#090c0b";
    for (const side of [-1, 1]) {
      context.beginPath();
      context.ellipse(
        side * 6 * unit,
        -7 * unit,
        1.7 * unit,
        3.6 * unit,
        side * 0.35,
        0,
        Math.PI * 2
      );
      context.fill();
    }
    context.restore();
  }

  paint(
    progress: number,
    time: number,
    delta: number,
    status: StoneRevealStatus
  ) {
    const { context, scene } = this;
    const { width, height } = scene;
    const unit = height / 550;
    const isMoving = status === "active" || status === "extracting";
    const { glow } = SNAKE_TONES[status];
    const edge = this.createEdgePath(progress, time, 0, height);

    context.clearRect(0, 0, width, height);
    context.drawImage(scene.stone, 0, 0);

    const restored = new Path2D(edge);
    restored.lineTo(0, height + 12);
    restored.lineTo(0, 0);
    restored.closePath();
    context.save();
    context.clip(restored);
    if (!isMoving) context.globalAlpha = 0.7;
    context.drawImage(scene.color, 0, 0);
    context.restore();

    // Brilho onde a pedra está voltando a ter cor.
    context.save();
    context.globalCompositeOperation = "lighter";
    for (const [size, alpha] of [
      [70, 0.05],
      [38, 0.08],
      [16, 0.16],
    ]) {
      context.strokeStyle = `rgba(${glow}, ${isMoving ? alpha : alpha / 2})`;
      context.lineWidth = size * unit;
      context.stroke(edge);
    }
    context.restore();
    context.strokeStyle = `rgba(${glow}, 0.8)`;
    context.lineWidth = 2 * unit;
    context.stroke(edge);

    this.moveChips(progress, time, delta, isMoving);
    this.drawChips(glow);
    this.drawSnake(progress, time, status, unit);
  }
}
