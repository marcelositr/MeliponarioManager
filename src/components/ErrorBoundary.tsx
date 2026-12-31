import { Component, type ErrorInfo, type ReactNode } from "react";

type ErrorBoundaryProps = {
  children: ReactNode;
  // When this value changes (for example, the active view), a caught error is
  // cleared so navigating elsewhere recovers without a full reload.
  resetKey?: string;
};

type ErrorBoundaryState = { hasError: boolean };

export class ErrorBoundary extends Component<ErrorBoundaryProps, ErrorBoundaryState> {
  state: ErrorBoundaryState = { hasError: false };

  static getDerivedStateFromError(): ErrorBoundaryState {
    return { hasError: true };
  }

  componentDidCatch(error: Error, info: ErrorInfo) {
    console.error("Erro inesperado de interface:", error, info.componentStack);
  }

  componentDidUpdate(previousProps: ErrorBoundaryProps) {
    if (this.state.hasError && previousProps.resetKey !== this.props.resetKey) {
      this.setState({ hasError: false });
    }
  }

  private retry = () => {
    this.setState({ hasError: false });
  };

  private reload = () => {
    window.location.reload();
  };

  render() {
    if (!this.state.hasError) return this.props.children;

    return (
      <section className="panel" role="alert" aria-live="assertive">
        <div className="panel-heading">
          <h2>Algo deu errado nesta tela</h2>
          <p>
            A interface encontrou um erro inesperado e interrompeu esta visualização para não
            exibir dados inconsistentes. Seus dados salvos não foram alterados.
          </p>
        </div>
        <div className="form-actions">
          <button className="button-secondary" type="button" onClick={this.retry}>
            Tentar novamente
          </button>
          <button type="button" onClick={this.reload}>
            Recarregar aplicação
          </button>
        </div>
      </section>
    );
  }
}
