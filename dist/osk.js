/**
 * sane-console - osk.js
 * On-Screen Keyboard (OSK) QWERTY en español, con soporte de mayúsculas, símbolos y modo contraseña.
 * Navegable con gamepad, teclado físico y touch/ratón.
 */

const LAYOUT_LOWER = [
  ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"],
  ["q", "w", "e", "r", "t", "y", "u", "i", "o", "p"],
  ["a", "s", "d", "f", "g", "h", "j", "k", "l", "ñ"],
  ["z", "x", "c", "v", "b", "n", "m", "á", "é", "í"],
  ["ó", "ú", ".", ",", "-", "_", "@", "/", "⌫", "ABC"],
];

const LAYOUT_UPPER = [
  ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"],
  ["Q", "W", "E", "R", "T", "Y", "U", "I", "O", "P"],
  ["A", "S", "D", "F", "G", "H", "J", "K", "L", "Ñ"],
  ["Z", "X", "C", "V", "B", "N", "M", "Á", "É", "Í"],
  ["Ó", "Ú", ".", ",", "-", "_", "@", "/", "⌫", "abc"],
];

const LAYOUT_SYMBOLS = [
  ["!", "@", "#", "$", "%", "^", "&", "*", "(", ")"],
  ["-", "_", "=", "+", "[", "]", "{", "}", ";", ":"],
  ["'", "\"", ",", ".", "/", "?", "\\", "|", "~", "`"],
  ["<", ">", "€", "¿", "¡", "°", "·", "§", "¬", ""],
  ["1", "2", "3", "4", "5", "6", "7", "8", "⌫", "abc"],
];

export class OnScreenKeyboard {
  constructor(options = {}) {
    this.onEnter = options.onEnter || (() => {});
    this.onClose = options.onClose || (() => {});
    this.onChange = options.onChange || (() => {});

    this.isOpen = false;
    this.targetInput = null;
    this.currentText = "";
    this.selectedIndex = 0;
    this.keysElements = [];
    this.actionElements = [];
    this.focusArea = "keys"; // "keys" | "actions"
    this.actionIndex = 2;
    this.mode = "lower"; // "lower" | "upper" | "symbols"
    this.mask = false;
    this.submitLabel = "Buscar";

    this.initDOM();
  }

  get layout() {
    if (this.mode === "upper") return LAYOUT_UPPER;
    if (this.mode === "symbols") return LAYOUT_SYMBOLS;
    return LAYOUT_LOWER;
  }

  initDOM() {
    this.rootEl = document.getElementById("osk-root");
    this.gridEl = document.getElementById("osk-grid");
    this.previewEl = document.getElementById("osk-preview");
    this.closeBtn = document.getElementById("osk-btn-close");
    this.actionsRow = this.rootEl?.querySelector(".osk-actions-row") || null;

    if (!this.rootEl || !this.gridEl) return;

    // Asegurar botón de símbolos "!#?" en la fila de acciones si no existe.
    if (this.actionsRow && !this.actionsRow.querySelector('[data-osk-action="symbols"]')) {
      const symBtn = document.createElement("button");
      symBtn.type = "button";
      symBtn.className = "osk-action-btn";
      symBtn.setAttribute("data-osk-action", "symbols");
      symBtn.textContent = "!#?";
      const clearBtn = this.actionsRow.querySelector('[data-osk-action="clear"]');
      if (clearBtn && clearBtn.nextSibling) {
        this.actionsRow.insertBefore(symBtn, clearBtn.nextSibling);
      } else {
        this.actionsRow.prepend(symBtn);
      }
    }

    this.submitBtn = this.rootEl.querySelector('[data-osk-action="submit"]');
    this.symBtn = this.rootEl.querySelector('[data-osk-action="symbols"]');

    this.renderKeys();

    if (this.closeBtn) {
      this.closeBtn.addEventListener("click", () => this.hide());
    }

    this.actionElements = Array.from(this.rootEl.querySelectorAll("[data-osk-action]"));
    this.actionElements.forEach((btn) => {
      btn.addEventListener("click", () => {
        const action = btn.getAttribute("data-osk-action");
        if (action === "clear") {
          this.currentText = "";
          this.syncTarget();
        } else if (action === "symbols") {
          this.mode = this.mode === "symbols" ? "lower" : "symbols";
          if (this.symBtn) this.symBtn.textContent = this.mode === "symbols" ? "abc" : "!#?";
          this.renderKeys();
          this.focusCurrentKey();
        } else if (action === "space") {
          this.currentText += " ";
          this.syncTarget();
        } else if (action === "submit") {
          this.submit();
        }
      });
    });

    const backdrop = this.rootEl.querySelector(".osk-backdrop");
    if (backdrop) {
      backdrop.addEventListener("click", () => this.hide());
    }

    window.addEventListener("keydown", (e) => {
      if (!this.isOpen) return;

      if (e.key === "Escape") {
        if (e.repeat) return;
        e.preventDefault();
        e.stopPropagation();
        this.hide();
        return;
      }

      if (e.key === "Enter") {
        e.preventDefault();
        e.stopPropagation();
        this.handleGamepadNav("confirm");
        return;
      }

      if (
        e.key === "ArrowUp" ||
        e.key === "ArrowDown" ||
        e.key === "ArrowLeft" ||
        e.key === "ArrowRight"
      ) {
        e.preventDefault();
        e.stopPropagation();
        this.handleGamepadNav(e.key.slice(5).toLowerCase());
        return;
      }

      if (e.key === "Backspace") {
        e.preventDefault();
        e.stopPropagation();
        this.currentText = this.currentText.slice(0, -1);
        this.syncTarget();
      }
    });
  }

  renderKeys() {
    if (!this.gridEl) return;
    this.gridEl.innerHTML = "";
    this.keysElements = [];

    this.layout.forEach((row) => {
      const rowEl = document.createElement("div");
      rowEl.className = "osk-row";
      row.forEach((char) => {
        const btn = document.createElement("button");
        btn.type = "button";
        btn.className = "osk-key";
        if (!char) {
          btn.disabled = true;
          btn.style.visibility = "hidden";
          btn.setAttribute("tabindex", "-1");
        } else {
          btn.textContent = char;
          btn.setAttribute("tabindex", "0");
          btn.setAttribute("data-nav", "osk");
          btn.addEventListener("click", () => {
            if (char === "⌫") {
              this.currentText = this.currentText.slice(0, -1);
              this.syncTarget();
            } else if (char === "ABC" || char === "abc") {
              this.mode = this.mode === "upper" ? "lower" : this.mode === "symbols" ? "lower" : "upper";
              if (this.symBtn) this.symBtn.textContent = this.mode === "symbols" ? "abc" : "!#?";
              this.renderKeys();
              this.focusCurrentKey();
              return;
            } else {
              this.currentText += char;
              this.syncTarget();
            }
          });
        }
        rowEl.appendChild(btn);
        this.keysElements.push(btn);
      });
      this.gridEl.appendChild(rowEl);
    });
  }

  syncTarget() {
    this.updatePreview();
    if (this.targetInput) {
      this.targetInput.value = this.currentText;
      this.targetInput.dispatchEvent(new Event("input", { bubbles: true }));
    }
    this.onChange(this.currentText);
  }

  show(targetInput = null, initialText = "", opts = {}) {
    this.isOpen = true;
    this.targetInput = targetInput;
    this.currentText = initialText ?? (targetInput ? targetInput.value : "");
    this.mask =
      typeof opts.mask === "boolean"
        ? opts.mask
        : Boolean(targetInput && targetInput.type === "password");
    this.submitLabel = opts.submitLabel || (this.mask ? "Confirmar" : "Buscar");
    this.mode = "lower";
    if (this.symBtn) this.symBtn.textContent = "!#?";
    if (this.submitBtn) this.submitBtn.textContent = this.submitLabel;
    this.renderKeys();

    if (this.rootEl) {
      this.rootEl.classList.remove("hidden");
    }
    this.updatePreview();
    this.focusArea = "keys";
    this.selectedIndex = 0;
    this.actionIndex = Math.max(0, this.actionElements.length - 1);
    this.focusCurrentKey();
  }

  hide() {
    this.isOpen = false;
    if (this.rootEl) {
      this.rootEl.classList.add("hidden");
    }
    this.onClose(this.currentText);
    if (this.targetInput) {
      this.targetInput.focus();
    }
  }

  updatePreview() {
    if (this.previewEl) {
      this.previewEl.textContent = this.mask
        ? "•".repeat(this.currentText.length)
        : this.currentText;
    }
    if (this.targetInput) {
      this.targetInput.value = this.currentText;
    }
  }

  submit() {
    const val = this.currentText;
    this.onEnter(val);
    if (this.targetInput) {
      this.targetInput.value = val;
      this.targetInput.dispatchEvent(new Event("change", { bubbles: true }));
    }
    this.hide();
  }

  focusCurrentKey() {
    this.rootEl?.querySelectorAll(".osk-focused").forEach((el) => el.classList.remove("osk-focused"));
    const el =
      this.focusArea === "actions"
        ? this.actionElements[this.actionIndex]
        : this.keysElements[this.selectedIndex];
    if (el && !el.disabled) {
      el.classList.add("osk-focused");
      el.focus();
    }
  }

  handleGamepadNav(action) {
    if (!this.isOpen) return;
    const cols = 10;
    const total = this.keysElements.length;
    const actCount = this.actionElements.length;

    if (action === "confirm") {
      const el =
        this.focusArea === "actions"
          ? this.actionElements[this.actionIndex]
          : this.keysElements[this.selectedIndex];
      if (el && !el.disabled) el.click();
      return;
    }
    if (action === "back") {
      this.hide();
      return;
    }

    if (this.focusArea === "actions" && actCount > 0) {
      if (action === "right") {
        this.actionIndex = (this.actionIndex + 1) % actCount;
      } else if (action === "left") {
        this.actionIndex = (this.actionIndex - 1 + actCount) % actCount;
      } else if (action === "up") {
        this.focusArea = "keys";
        const frac = actCount > 1 ? this.actionIndex / (actCount - 1) : 0.5;
        const targetCol = Math.min(cols - 1, Math.round(frac * (cols - 1)));
        this.selectedIndex = Math.max(0, total - cols) + targetCol;
        if (this.keysElements[this.selectedIndex]?.disabled) {
          this.selectedIndex = Math.max(0, this.selectedIndex - 1);
        }
      }
      this.focusCurrentKey();
      return;
    }

    const stepValid = (start, delta) => {
      let idx = (start + delta + total) % total;
      for (let i = 0; i < total; i++) {
        if (!this.keysElements[idx]?.disabled) return idx;
        idx = (idx + delta + total) % total;
      }
      return start;
    };

    if (action === "right") {
      this.selectedIndex = stepValid(this.selectedIndex, 1);
    } else if (action === "left") {
      this.selectedIndex = stepValid(this.selectedIndex, -1);
    } else if (action === "down") {
      if (this.selectedIndex + cols < total) {
        let next = this.selectedIndex + cols;
        if (this.keysElements[next]?.disabled) next = stepValid(next, -1);
        this.selectedIndex = next;
      } else if (actCount > 0) {
        const col = this.selectedIndex % cols;
        this.focusArea = "actions";
        this.actionIndex = Math.min(
          actCount - 1,
          Math.floor((col / cols) * actCount)
        );
      }
    } else if (action === "up") {
      if (this.selectedIndex - cols >= 0) {
        let next = this.selectedIndex - cols;
        if (this.keysElements[next]?.disabled) next = stepValid(next, -1);
        this.selectedIndex = next;
      }
    }
    this.focusCurrentKey();
  }
}
