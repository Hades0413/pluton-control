import { Component, type ReactNode } from 'react';
import { ErrorState } from '../components/States';

/** Un fallo al dibujar una página no se lleva la navegación. */
export class ErrorBoundary extends Component<{ children: ReactNode }, { failed: boolean }> {
  override state = { failed: false };

  static getDerivedStateFromError() {
    return { failed: true };
  }

  override render() {
    return this.state.failed ? (
      <ErrorState code="unknown" onRetry={() => this.setState({ failed: false })} />
    ) : (
      this.props.children
    );
  }
}
