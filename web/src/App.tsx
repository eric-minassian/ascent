import { Button } from '@eric-minassian/design/button';
import { Empty, EmptyDescription, EmptyHeader, EmptyTitle } from '@eric-minassian/design/empty';
import { Spinner } from '@eric-minassian/design/spinner';
import { PanelRight } from 'lucide-react';
import { useEffect, useState } from 'react';
import { SceneView } from './scene/SceneView.tsx';
import { useStore } from './state/store.ts';
import { SidePanel } from './ui/SidePanel.tsx';
import { Telemetry } from './ui/Telemetry.tsx';
import { Timeline } from './ui/Timeline.tsx';
import { TopBar } from './ui/TopBar.tsx';

const panel = 'surface-glass rounded-xl border';

function hasWebGL(): boolean {
  try {
    const canvas = document.createElement('canvas');
    return !!canvas.getContext('webgl2');
  } catch {
    return false;
  }
}

export function App() {
  const run = useStore((s) => s.run);
  const status = useStore((s) => s.status);
  const error = useStore((s) => s.error);
  const [webgl] = useState(hasWebGL);
  const [sideOpen, setSideOpen] = useState(() => window.matchMedia('(min-width: 768px)').matches);

  useEffect(() => {
    void useStore.getState().load();
  }, []);

  return (
    <div className="relative h-dvh w-full overflow-hidden bg-black text-foreground">
      {webgl ? (
        <SceneView />
      ) : (
        <Empty className="absolute inset-0">
          <EmptyHeader>
            <EmptyTitle>3D view unavailable</EmptyTitle>
            <EmptyDescription>
              This browser has WebGL 2 turned off. The panels still show the simulation.
            </EmptyDescription>
          </EmptyHeader>
        </Empty>
      )}

      <div className="pointer-events-none absolute inset-0 flex flex-col gap-2 p-2 sm:gap-3 sm:p-3">
        <div className={`${panel} pointer-events-auto px-3 py-2`}>
          <TopBar />
        </div>

        <div className="flex min-h-0 flex-1 items-start justify-between gap-3">
          <div className={`${panel} pointer-events-auto w-60 p-3 max-sm:hidden`}>
            {run ? <Telemetry /> : <Loading status={status} error={error} />}
          </div>
          <div className="flex min-h-0 flex-col items-end gap-2 self-stretch max-sm:hidden">
            {sideOpen ? (
              <div className={`${panel} pointer-events-auto flex min-h-0 w-80 flex-1 flex-col overflow-hidden`}>
                <div className="flex items-center justify-end px-1.5 pt-1.5">
                  <Button size="icon-xs" variant="ghost" aria-label="Hide panel" onClick={() => setSideOpen(false)}>
                    <PanelRight />
                  </Button>
                </div>
                <SidePanel />
              </div>
            ) : (
              <Button
                size="icon-sm"
                variant="glass"
                className="pointer-events-auto"
                aria-label="Show panel"
                onClick={() => setSideOpen(true)}
              >
                <PanelRight />
              </Button>
            )}
          </div>
        </div>

        <div className={`${panel} pointer-events-auto px-2 py-1.5`}>
          <Timeline />
        </div>
        <MobilePanels />
      </div>
    </div>
  );
}

function Loading({ status, error }: { status: string; error: string | null }) {
  if (status === 'error') return <p className="text-sm text-destructive-foreground">{error}</p>;
  return (
    <div className="flex items-center gap-2 text-sm text-muted-foreground">
      <Spinner className="size-4" />
      Simulating
    </div>
  );
}

/** On phones the side panels live behind tabs under the timeline. */
function MobilePanels() {
  const [open, setOpen] = useState<'telemetry' | 'details' | null>(null);
  return (
    <div className="pointer-events-auto flex flex-col gap-2 sm:hidden">
      <div className="flex gap-2">
        <Button
          size="sm"
          variant="glass"
          className="flex-1"
          onClick={() => setOpen(open === 'telemetry' ? null : 'telemetry')}
        >
          Telemetry
        </Button>
        <Button
          size="sm"
          variant="glass"
          className="flex-1"
          onClick={() => setOpen(open === 'details' ? null : 'details')}
        >
          Details
        </Button>
      </div>
      {open === 'telemetry' && (
        <div className={`${panel} max-h-[45dvh] overflow-auto p-3`}>
          <Telemetry />
        </div>
      )}
      {open === 'details' && (
        <div className={`${panel} flex h-[55dvh] flex-col overflow-hidden`}>
          <SidePanel />
        </div>
      )}
    </div>
  );
}
