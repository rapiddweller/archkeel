import { BindingKind, Shape, shapeLinks, Unproven, type ShapeLink, type TypeShape } from "../model/type-shape.js";

const causes: Record<Unproven, string> = {
  [Unproven.Hidden]: "name hidden by another binder",
  [Unproven.MissingCompilerEvidence]: "no compiler evidence",
  [Unproven.MissingDefinition]: "definition not in scan",
  [Unproven.UnsupportedForm]: "unsupported form",
  [Unproven.GenericParameter]: "type chosen by the caller",
  [Unproven.TraitSelf]: "implementing type not known here",
  [Unproven.AssociatedType]: "associated type resolved at the use site",
  [Unproven.NotSole]: "several candidates",
  [Unproven.StarImport]: "a star import can bind this name",
  [Unproven.UnreadImport]: "import not followed",
  [Unproven.Unbound]: "name not bound",
  [Unproven.Dotted]: "qualified name not bound",
  [Unproven.LazyClassNamespace]: "class namespace can hide this name",
};

function BindingText({ link, language, onLink }: {
  link: ShapeLink;
  language?: string | null;
  onLink(id: string): void;
}) {
  switch (link.kind) {
    case BindingKind.Defined: {
      const { target } = link;
      return target ? <a href="#selection-details" onClick={event => {
        event.preventDefault();
        onLink(target);
      }}>{link.text}</a> : <>{link.text} <small>(definition link not published)</small></>;
    }
    case BindingKind.Unproven: {
      const cause = language === "rust" && link.cause === Unproven.Hidden
        ? "hidden generic binder" : causes[link.cause];
      return <>{link.text} <small>({cause})</small></>;
    }
    default: return <>{link.text} <small>(external, no source in scan)</small></>;
  }
}

export function SignatureType({ shape, text, language, onLink }: {
  shape?: TypeShape;
  text?: string | null;
  language?: string | null;
  onLink(id: string): void;
}) {
  const written = shape && "text" in shape ? shape.text : text ?? "type not published";
  const bindings = shape ? shapeLinks(shape) : [];
  const head = bindings[0];
  if (shape?.shape === Shape.Named && head) {
    return <BindingText link={head} language={language} onLink={onLink} />;
  }
  return <>{written}{bindings.length ? <span className="inspector-type-bindings">
    {bindings.map((link, index) => <span key={index}>
      <BindingText link={link} language={language} onLink={onLink} />
    </span>)}
  </span> : null}</>;
}
