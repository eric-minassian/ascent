import { Button } from '@eric-minassian/design/button';
import { Empty, EmptyContent, EmptyDescription, EmptyHeader, EmptyTitle } from '@eric-minassian/design/empty';
import { captureError } from '@ericminassian/platform/client';
import { Component, type ReactNode } from 'react';

/** Reports what a component throws while rendering and shows a fallback instead of a blank page. */
export class ErrorBoundary extends Component<{ children: ReactNode }, { failed: boolean }> {
  override state = { failed: false };

  static getDerivedStateFromError() {
    return { failed: true };
  }

  override componentDidCatch(error: unknown) {
    captureError(error);
  }

  override render() {
    if (!this.state.failed) return this.props.children;
    return (
      <Empty className="min-h-dvh" size="compact">
        <EmptyHeader>
          <EmptyTitle>Something went wrong</EmptyTitle>
          <EmptyDescription>The error was reported. Reloading usually fixes it.</EmptyDescription>
        </EmptyHeader>
        <EmptyContent>
          <Button onClick={() => window.location.reload()} size="sm" variant="outline">
            Reload
          </Button>
        </EmptyContent>
      </Empty>
    );
  }
}
