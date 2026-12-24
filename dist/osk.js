/**
 * sane-console - osk.js
 * On-Screen Keyboard (OSK) QWERTY en español, gamepad/touch/keyboard navigable.
 */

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
    this.actionIndex = 2; // "Buscar" por defecto al bajar

    this.layout = [
      ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"],
      ["q", "w", "e", "r", "t", "y", "u", "i", "o", "p"],
      ["a", "s", "d", "f", "g", "h", "j", "k", "l", "ñ"],
      ["z", "x", "c", "v", "b", "n", "m", "á", "é", "í"],
      ["ó", "ú", ".", ",", "-", "_", "@", "/", "⌫", "ABC"]
    ];

    this.initDOM();
  }

  initDOM() {
    this.rootEl = document.getElementById("osk-root");
    this.gridEl = document.getElementById("osk-grid");
    this.previewEl = document.getElementById("osk-preview");
    this.closeBtn = document.getElementById("osk-btn-close");

    if (!this.rootEl || !this.gridEl) return;

    this.renderKeys();

    // Close button
    if (this.closeBtn) {
      this.closeBtn.addEventListener("click", () => this.hide());
    }

    // Action buttons
    this.actionElements = Array.from(this.rootEl.querySelectorAll("[data-osk-action]"));
    this.actionElements.forEach(btn => {
      btn.addEventListener("click", (e) => {
        const action = btn.getAttribute("data-osk-action");
        if (action === "clear") {
          this.currentText = "";
          this.updatePreview();
        } else if (action === "space") {
          this.currentText += " ";
          this.updatePreview();
        } else if (action === "submit") {
          this.submit();
        }
      });
    });

    // Backdrop click
    const backdrop = this.rootEl.querySelector(".osk-backdrop");
    if (backdrop) {
      backdrop.addEventListener("click", () => this.hide());
    }

    // Physical keyboard auto-hide listener
    window.addEventListener("keydown", (e) => {
      if (this.isOpen && e.key && !e.repeat && !e.metaKey && !e.ctrlKey && !e.altKey) {
        // If user types on physical keyboard, optionally sync or hide OSK
        if (e.key === "Escape") {
          this.hide();
        }
      }
    });
  }

  renderKeys() {
    if (!this.gridEl) return;
    this.gridEl.innerHTML = "";
    this.keysElements = [];

    this.layout.forEach((row, rIdx) => {
      row.forEach((char, cIdx) => {
        const btn = document.createElement("button");
        btn.className = "osk-key";
        btn.textContent = char;
        btn.setAttribute("tabindex", "0");
        btn.setAttribute("data-nav", "osk");

        btn.addEventListener("click", () => {
          if (char === "⌫") {
            this.currentText = this.currentText.slice(0, -1);
          } else if (char === "ABC") {
            // Toggle case or shift (optional placeholder)
          } else {
            this.currentText += char;
          }
          this.updatePreview();
          if (this.targetInput) {
            this.targetInput.value = this.currentText;
            this.targetInput.dispatchEvent(new Event("input", { bubbles: true }));
          }
          this.onChange(this.currentText);
        });

        this.gridEl.appendChild(btn);
        this.keysElements.push(btn);
      });
    });
  }

  show(targetInput = null, initialText = "") {
    this.isOpen = true;
    this.targetInput = targetInput;
    this.currentText = initialText || (targetInput ? targetInput.value : "");
    if (this.rootEl) {
      this.rootEl.style.display = "flex";
    }
    this.updatePreview();
    this.focusArea = "keys";
    this.selectedIndex = 0;
    this.focusCurrentKey();
  }

  hide() {
    this.isOpen = false;
    if (this.rootEl) {
      this.rootEl.style.display = "none";
    }
    this.onClose(this.currentText);
    if (this.targetInput) {
      this.targetInput.focus();
    }
  }

  updatePreview() {
    if (this.previewEl) {
      this.previewEl.textContent = this.currentText;
    }
    if (this.targetInput) {
      this.targetInput.value = this.currentText;
    }
  }

  submit() {
    this.onEnter(this.currentText);
    if (this.targetInput) {
      this.targetInput.value = this.currentText;
      this.targetInput.dispatchEvent(new Event("change", { bubbles: true }));
    }
    this.hide();
  }

  focusCurrentKey() {
    const el =
      this.focusArea === "actions"
        ? this.actionElements[this.actionIndex]
        : this.keysElements[this.selectedIndex];
    if (el) el.focus();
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
      if (el) el.click();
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
        const targetCol = this.actionIndex === 0 ? 1 : this.actionIndex === 1 ? 4 : 8;
        this.selectedIndex = Math.max(0, total - cols) + targetCol;
      }
      this.focusCurrentKey();
      return;
    }

    if (action === "right") {
      this.selectedIndex = (this.selectedIndex + 1) % total;
    } else if (action === "left") {
      this.selectedIndex = (this.selectedIndex - 1 + total) % total;
    } else if (action === "down") {
      if (this.selectedIndex + cols < total) {
        this.selectedIndex += cols;
      } else if (actCount > 0) {
        const col = this.selectedIndex % cols;
        this.focusArea = "actions";
        this.actionIndex = col <= 2 ? 0 : col <= 6 ? 1 : 2;
      }
    } else if (action === "up") {
      if (this.selectedIndex - cols >= 0) {
        this.selectedIndex -= cols;
      }
    }
    this.focusCurrentKey();
  }
}
