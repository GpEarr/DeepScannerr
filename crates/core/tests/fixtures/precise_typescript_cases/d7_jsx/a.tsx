declare const React: any;
export function Button(props: { onClick: () => void }) { return null; }
export function save() {}
export function Page() {
  return <Button onClick={save} />;
}
