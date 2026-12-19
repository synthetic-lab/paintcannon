import type {
  NativeBatchCommand,
  NativeBatchIdMapping,
  NativeBinding,
  NativeKeyboardEvent,
  NativeEvent,
  NativePaintCannon,
  NativeScrollbarHit,
  NativeScrollMetrics,
  NerdFontSet,
  TerminalMouseEvent,
  TerminalSize,
} from "../main.ts";

export interface NativeTextControlState {
  value: string;
  cursor: number;
  focused: boolean;
  placeholder: string;
}

export interface NativeStyleMutation {
  id: number;
  property: string;
  value: string;
}

export type NativeIntersectionObservation = {
  observerId: number;
  targetId: number;
  rootId: number | undefined | null;
  rootMargin: string[];
  thresholds: number[];
};

export function createMockNativeBinding(instances: MockNativePaintCannon[] = []): NativeBinding {
  return {
    PaintCannon: class extends MockNativePaintCannon {
      constructor(
        forceCompatMode?: boolean,
        alternateScreen?: boolean,
        captureMouse?: boolean,
        captureCtrlC?: boolean,
        fps?: number,
        onEventsAvailable?: () => void,
        programName?: string,
      ) {
        super(
          forceCompatMode,
          alternateScreen,
          captureMouse,
          captureCtrlC,
          fps,
          onEventsAvailable,
          programName,
        );
        instances.push(this);
      }
    },
  };
}

export class MockNativePaintCannon implements NativePaintCannon {
  programStatusReports: Array<
    Parameters<NativePaintCannon["setProgramStatus"]>[0] | { clear: string | undefined }
  > = [];
  setProgramStatus(report: Parameters<NativePaintCannon["setProgramStatus"]>[0]): void {
    this.programStatusReports.push(report);
  }
  clearProgramStatus(id?: string): void {
    this.programStatusReports.push({ clear: id });
  }
  richPasteSupported = false;
  async supportsRichPaste(): Promise<boolean> {
    return this.richPasteSupported;
  }
  async readLocalPasteImage(): Promise<NonNullable<NativeEvent["pasteImage"]> | null> {
    return null;
  }
  notificationsSupported = true;
  notificationsCanClose = false;
  async notificationSupportsClose(): Promise<boolean> {
    return this.notificationsCanClose;
  }
  async notificationPermission(): Promise<boolean> {
    return this.notificationsSupported;
  }
  notifications: Array<{
    id: number;
    options: Parameters<NativePaintCannon["showNotification"]>[1];
  }> = [];
  closedNotifications: number[] = [];
  showNotification(
    id: number,
    options: Parameters<NativePaintCannon["showNotification"]>[1],
  ): void {
    this.notifications.push({ id, options });
  }
  closeNotification(id: number): void {
    this.closedNotifications.push(id);
  }
  symbolsForLegacyComputing = false;
  async hasSymbolsForLegacyComputing(): Promise<boolean> {
    return this.symbolsForLegacyComputing;
  }
  supportedNerdFontSets = new Set<NerdFontSet>();
  async hasNerdFontSet(set: NerdFontSet): Promise<boolean> {
    return this.supportedNerdFontSets.has(set);
  }
  readonly kittyKeyboardEnabled = false;
  interruptedByCtrlC = false;
  rendererStopped = false;
  interruptWhenStyleMutationFails = false;
  private focused = true;
  renderSyncCalls = 0;
  eventNotifications = 0;
  stopCalls = 0;
  releaseTerminalCalls = 0;
  captureTerminalCalls = 0;
  suspendProcessGroupCalls = 0;
  interruptProcessGroupCalls = 0;
  targetIdAtPoint: number | null = null;
  scrollbarHitAtPoint: NativeScrollbarHit | null = null;
  cursorAtPoint: number | null = null;
  cursorVisualPositions = new Map<number, { row: number; column: number }>();
  visualLineRanges = new Map<string, { start: number; end: number }>();
  events: NativeEvent[] = [];
  rootId: number | undefined;
  viewportId: number | undefined;
  appendedChildren: Array<{ parent: number; child: number }> = [];
  destroyedNodes: number[] = [];
  textControls = new Map<number, NativeTextControlState>();
  styleMutations: NativeStyleMutation[] = [];
  intersectionObservations: NativeIntersectionObservation[] = [];
  unobservedIntersections: Array<{ observerId: number; targetId: number }> = [];
  disconnectedIntersectionObservers: number[] = [];
  scrollMetricsById = new Map<number, NativeScrollMetrics>();
  private nextId = 1;

  constructor(
    readonly forceCompatMode = false,
    readonly alternateScreen = false,
    readonly captureMouse = false,
    readonly captureCtrlC = false,
    public fps = 60,
    private readonly onEventsAvailable: () => void = () => {},
    readonly programName?: string,
  ) {}

  createDiv(): number {
    return this.allocateId();
  }

  createSpan(): number {
    return this.allocateId();
  }

  createImage(): number {
    return this.allocateId();
  }

  createInput(): number {
    const id = this.allocateId();
    this.textControls.set(id, emptyTextControlState());
    return id;
  }

  createTextArea(): number {
    const id = this.allocateId();
    this.textControls.set(id, emptyTextControlState());
    return id;
  }

  createTextNode(_text: string): number {
    return this.allocateId();
  }

  setTextNodeValue(_id: number, _text: string): void {}
  readonly anchorHrefs = new Map<number, string>();
  setAnchorHref(id: number, href: string): void {
    this.anchorHrefs.set(id, href);
  }
  setImageSource(_id: number, _src: string): void {}

  setInputValue(id: number, value: string, cursor: number): void {
    this.setTextControlValue(id, value, cursor);
  }

  setInputFocused(id: number, focused: boolean): void {
    this.setTextControlFocused(id, focused);
  }

  setInputPlaceholder(id: number, placeholder: string): void {
    this.setTextControlPlaceholder(id, placeholder);
  }

  setTextAreaValue(id: number, value: string, cursor: number): void {
    this.setTextControlValue(id, value, cursor);
  }

  setTextAreaFocused(id: number, focused: boolean): void {
    this.setTextControlFocused(id, focused);
  }

  setTextAreaPlaceholder(id: number, placeholder: string): void {
    this.setTextControlPlaceholder(id, placeholder);
  }

  moveTextAreaCursorVertically(_id: number, _direction: number): number | null {
    return null;
  }

  getTextAreaCursorVisualPosition(id: number): { row: number; column: number } | null {
    return this.cursorVisualPositions.get(id) ?? null;
  }

  getTextAreaVisualLineRange(id: number, row: number): { start: number; end: number } | null {
    return this.visualLineRanges.get(`${id}:${row}`) ?? null;
  }

  setTextControlCursorAtPoint(_id: number, _x: number, _y: number): number | null {
    return this.cursorAtPoint;
  }

  setRoot(id: number): void {
    this.rootId = id;
  }
  setViewport(id: number): void {
    this.viewportId = id;
  }
  appendChild(parent: number, child: number): void {
    this.appendedChildren.push({ parent, child });
  }
  insertChildBefore(_parent: number, _child: number, _before: number): void {}
  detachNode(_id: number): void {}
  destroyNode(id: number): void {
    this.destroyedNodes.push(id);
  }
  setStyleProperty(id: number, property: string, value: string): void {
    if (this.rendererStopped) {
      if (this.interruptWhenStyleMutationFails) {
        this.interruptedByCtrlC = true;
      }
      throw new Error("renderer thread stopped");
    }
    this.styleMutations.push({ id, property, value });
  }

  applyBatch(commands: NativeBatchCommand[]): NativeBatchIdMapping[] {
    const mappings: NativeBatchIdMapping[] = [];
    for (const command of commands) {
      if (command.type.startsWith("create") && command.id !== undefined && command.id < 0) {
        mappings.push({ temporaryId: command.id, id: this.allocateId() });
      }
    }
    for (const command of commands) {
      if (
        command.type === "appendChild" &&
        command.parent !== undefined &&
        command.child !== undefined
      ) {
        this.appendChild(
          resolveBatchId(command.parent, mappings),
          resolveBatchId(command.child, mappings),
        );
      }
      if (
        command.type === "setAnchorHref" &&
        command.id !== undefined &&
        command.text !== undefined
      ) {
        this.setAnchorHref(resolveBatchId(command.id, mappings), command.text);
      }
      if (command.type === "destroyNode" && command.id !== undefined) {
        this.destroyNode(resolveBatchId(command.id, mappings));
      }
      if (
        command.type === "setStyleProperty" &&
        command.id !== undefined &&
        command.property !== undefined &&
        command.value !== undefined
      ) {
        const id = resolveBatchId(command.id, mappings);
        this.setStyleProperty(id, command.property, command.value);
      }
    }
    return mappings;
  }

  terminalSize(): TerminalSize {
    return {
      cols: 80,
      rows: 24,
      pixelWidth: 800,
      pixelHeight: 480,
    };
  }

  get hasFocus(): boolean {
    return this.focused;
  }

  renderSync(): void {
    this.renderSyncCalls += 1;
  }

  setFrameRate(fps: number): void {
    this.fps = fps;
  }

  invalidateFrame(): void {}

  notifyEvents(): void {
    this.eventNotifications += 1;
    this.onEventsAvailable();
  }

  drainEvents(): NativeEvent[] {
    const events = this.events;
    this.events = [];
    return events;
  }

  observeIntersection(
    observerId: number,
    targetId: number,
    rootId: number | undefined | null,
    rootMargin: string[],
    thresholds: number[],
  ): void {
    this.intersectionObservations.push({
      observerId,
      targetId,
      rootId,
      rootMargin,
      thresholds,
    });
  }

  unobserveIntersection(observerId: number, targetId: number): void {
    this.unobservedIntersections.push({ observerId, targetId });
  }

  disconnectIntersectionObserver(observerId: number): void {
    this.disconnectedIntersectionObservers.push(observerId);
  }

  queueFocusEvent(type: "focus" | "blur"): void {
    this.focused = type === "focus";
    this.events.push({ kind: "focus", focus: { type } });
  }

  clickEventForMouseClick(): null {
    return null;
  }

  targetIdForPoint(): number | null {
    return this.targetIdAtPoint;
  }

  scrollbarHitForPoint(): NativeScrollbarHit | null {
    return this.scrollbarHitAtPoint;
  }

  setScrollOffset(id: number, scrollLeft: number, scrollTop: number): NativeScrollMetrics {
    const current = this.scrollMetrics(id);
    const maxLeft = Math.max(0, current.scrollWidth - current.clientWidth);
    const maxTop = Math.max(0, current.scrollHeight - current.clientHeight);
    const metrics = {
      ...current,
      scrollLeft: Math.min(maxLeft, Math.max(0, Math.floor(scrollLeft))),
      scrollTop: Math.min(maxTop, Math.max(0, Math.floor(scrollTop))),
    };
    this.scrollMetricsById.set(id, metrics);
    return metrics;
  }

  scrollMetrics(id: number): NativeScrollMetrics {
    return (
      this.scrollMetricsById.get(id) ?? {
        scrollLeft: 0,
        scrollTop: 0,
        scrollWidth: 0,
        scrollHeight: 0,
        clientWidth: 0,
        clientHeight: 0,
      }
    );
  }

  setSyntheticKeyupDelay(_delayMs: number): void {}

  releaseTerminal(): void {
    this.releaseTerminalCalls += 1;
  }

  captureTerminal(): void {
    this.captureTerminalCalls += 1;
  }

  interruptProcessGroup(): void {
    this.interruptProcessGroupCalls += 1;
  }

  suspendProcessGroup(): void {
    this.suspendProcessGroupCalls += 1;
  }

  stop(): void {
    this.stopCalls += 1;
  }

  private allocateId(): number {
    const id = this.nextId;
    this.nextId += 1;
    return id;
  }

  private setTextControlValue(id: number, value: string, cursor: number): void {
    this.ensureTextControl(id).value = value;
    this.ensureTextControl(id).cursor = cursor;
  }

  private setTextControlFocused(id: number, focused: boolean): void {
    this.ensureTextControl(id).focused = focused;
  }

  private setTextControlPlaceholder(id: number, placeholder: string): void {
    this.ensureTextControl(id).placeholder = placeholder;
  }

  private ensureTextControl(id: number): NativeTextControlState {
    let state = this.textControls.get(id);
    if (state === undefined) {
      state = emptyTextControlState();
      this.textControls.set(id, state);
    }
    return state;
  }
}

function resolveBatchId(id: number, mappings: NativeBatchIdMapping[]): number {
  if (id >= 0) {
    return id;
  }

  return mappings.find(mapping => mapping.temporaryId === id)?.id ?? id;
}

export function keyDown(
  key: string,
  options: Partial<NativeKeyboardEvent> = {},
): NativeKeyboardEvent {
  return {
    type: "keydown",
    key,
    code: options.code ?? (key.length === 1 ? `Key${key.toUpperCase()}` : key),
    ctrlKey: false,
    altKey: false,
    metaKey: false,
    shiftKey: false,
    repeat: false,
    ...options,
  };
}

export function keyboardInput(event: NativeKeyboardEvent): NativeEvent {
  return { kind: "keyboard", keyboard: event };
}

export function pasteInput(data: string): NativeEvent {
  return { kind: "paste", paste: data };
}

export function clipboardWriteInput(text: string, success = true): NativeEvent {
  return { kind: "clipboardWrite", clipboardWrite: { text, success } };
}

export function mouseEvent(
  type: TerminalMouseEvent["type"],
  options: Partial<TerminalMouseEvent> = {},
): NativeEvent {
  return {
    kind: "mouse",
    mouse: {
      type,
      x: 1,
      y: 1,
      button: 0,
      deltaX: 0,
      deltaY: 0,
      ctrlKey: false,
      altKey: false,
      metaKey: false,
      shiftKey: false,
      ...options,
    },
  };
}

export function resizeEvent(cols: number, rows: number): NativeEvent {
  return { kind: "resize", resize: { cols, rows } };
}

function emptyTextControlState(): NativeTextControlState {
  return {
    value: "",
    cursor: 0,
    focused: false,
    placeholder: "",
  };
}
