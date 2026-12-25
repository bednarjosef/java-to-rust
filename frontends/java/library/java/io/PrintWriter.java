package library.java.io;

import java.io.IOException;

/** Writes the texts of values, and never fails. */
public class PrintWriter extends Writer {
    private final Writer to;
    private boolean trouble;

    public PrintWriter(Writer to) {
        this.to = to;
    }

    public PrintWriter(Writer to, boolean flushing) {
        this(to);
    }

    public PrintWriter(OutputStream out) {
        this(new OutputStreamWriter(out));
    }

    public PrintWriter(OutputStream out, boolean flushing) {
        this(out);
    }

    @Override
    public void write(char[] from, int start, int count) {
        try {
            to.write(from, start, count);
        } catch (IOException e) {
            trouble = true;
        }
    }

    @Override
    public void write(int c) {
        try {
            to.write(c);
        } catch (IOException e) {
            trouble = true;
        }
    }

    @Override
    public void write(String text) {
        try {
            to.write(text);
        } catch (IOException e) {
            trouble = true;
        }
    }

    @Override
    public PrintWriter append(CharSequence text) {
        write(String.valueOf(text));
        return this;
    }

    @Override
    public PrintWriter append(char c) {
        write(c);
        return this;
    }

    public void print(boolean value) {
        write(String.valueOf(value));
    }

    public void print(char value) {
        write(value);
    }

    public void print(int value) {
        write(String.valueOf(value));
    }

    public void print(long value) {
        write(String.valueOf(value));
    }

    public void print(double value) {
        write(String.valueOf(value));
    }

    public void print(char[] value) {
        write(new String(value));
    }

    public void print(String value) {
        write(String.valueOf(value));
    }

    public void print(Object value) {
        write(String.valueOf(value));
    }

    public void println() {
        write("\n");
    }

    public void println(boolean value) {
        write(value + "\n");
    }

    public void println(char value) {
        write(value + "\n");
    }

    public void println(int value) {
        write(value + "\n");
    }

    public void println(long value) {
        write(value + "\n");
    }

    public void println(double value) {
        write(value + "\n");
    }

    public void println(char[] value) {
        write(new String(value) + "\n");
    }

    public void println(String value) {
        write(value + "\n");
    }

    public void println(Object value) {
        write(value + "\n");
    }

    public PrintWriter printf(String form, Object... values) {
        write(String.format(form, values));
        return this;
    }

    public PrintWriter format(String form, Object... values) {
        write(String.format(form, values));
        return this;
    }

    public boolean checkError() {
        flush();
        return trouble;
    }

    @Override
    public void flush() {
        try {
            to.flush();
        } catch (IOException e) {
            trouble = true;
        }
    }

    @Override
    public void close() {
        try {
            to.close();
        } catch (IOException e) {
            trouble = true;
        }
    }
}
