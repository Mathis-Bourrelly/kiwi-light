import { ReactNode, useRef, useState } from "react";
import { createPortal } from "react-dom";

export type ConfirmRequest = {
  title: string;
  message: ReactNode;
  /// The label of the button that goes ahead, e.g. "Delete".
  confirm: string;
  danger?: boolean;
  /// A third way out besides going ahead and cancelling, e.g. "Don't save".
  alternative?: string;
};

/// true: went ahead; false: cancelled; "alternative": took the third way.
export type ConfirmAnswer = boolean | "alternative";

/// A question asked in the app's own dialog rather than the system's: it
/// looks like the rest, and Enter / Escape answer it.
///
/// `ask` resolves true when the user goes ahead; the element has to be
/// rendered somewhere for the dialog to show.
export function useConfirm(): [ReactNode, (request: ConfirmRequest) => Promise<ConfirmAnswer>] {
  const [request, setRequest] = useState<ConfirmRequest | null>(null);
  const answer = useRef<(yes: ConfirmAnswer) => void>(() => {});

  function ask(next: ConfirmRequest): Promise<ConfirmAnswer> {
    answer.current(false);
    setRequest(next);
    return new Promise((resolve) => {
      answer.current = resolve;
    });
  }

  function close(yes: ConfirmAnswer) {
    setRequest(null);
    answer.current(yes);
    answer.current = () => {};
  }

  const element = request
    ? createPortal(
        <div
          className="modal-overlay"
          onMouseDown={(e) => {
            // React carries events up through the portal: a dialog behind
            // this one must not take the click as its own.
            e.stopPropagation();
            close(false);
          }}
          onKeyDown={(e) => {
            // Kept here: the page behind must not act on these keys too.
            e.stopPropagation();
            if (e.key === "Escape") close(false);
          }}
        >
          <div className="modal confirm-dialog" onMouseDown={(e) => e.stopPropagation()}>
            <div className="modal-header">
              <span>{request.title}</span>
            </div>
            <div className="modal-body confirm-dialog-body">{request.message}</div>
            <div className="confirm-dialog-actions">
              {request.alternative && (
                <button className="btn confirm-alternative" onClick={() => close("alternative")}>
                  {request.alternative}
                </button>
              )}
              <button className="btn" onClick={() => close(false)}>
                Cancel
              </button>
              <button className={request.danger ? "btn btn-danger-solid" : "btn btn-primary"} autoFocus onClick={() => close(true)}>
                {request.confirm}
              </button>
            </div>
          </div>
        </div>,
        document.body,
      )
    : null;

  return [element, ask];
}
