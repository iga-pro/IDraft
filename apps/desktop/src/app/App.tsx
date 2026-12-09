import { useEffect, useState } from 'react';
import { getState, onStateChanged, type EngineState } from '../lib/ipc';

export function App() {
  const [state, setState] = useState<EngineState | null>(null);

  useEffect(() => {
    getState().then(setState);
    const unlisten = onStateChanged((e) => setState(e.state));
    return () => {
      unlisten.then((f) => f());
    };
  }, []);

  return <pre className="p-4 text-sm">{JSON.stringify(state, null, 2)}</pre>;
}
