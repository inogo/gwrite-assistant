export class AppError extends Error {
    constructor(message, kind = 'message') {
        super(message);
        this.kind = kind;
        this.name = 'AppError';
    }

    userMessage() {
        return this.message;
    }

    static message(text) {
        return new AppError(text, 'message');
    }

    static config(text) {
        return new AppError(`Configuration problem: ${text}`, 'config');
    }

    static validation(text) {
        return new AppError(text, 'validation');
    }

    static clipboard(text) {
        return new AppError(text, 'clipboard');
    }

    static http(text) {
        return new AppError(`Could not reach the server: ${text}`, 'http');
    }

    static json(text) {
        return new AppError(`Unexpected response format: ${text}`, 'json');
    }
}
