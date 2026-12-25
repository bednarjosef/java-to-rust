package library.java.io;

import java.io.IOException;

/** Reads characters or whole lines from another reader. */
public class BufferedReader extends Reader {
    private final Reader from;
    private int ahead = -2;

    public BufferedReader(Reader from) {
        this.from = from;
    }

    public BufferedReader(Reader from, int size) {
        this(from);
    }

    @Override
    public int read() throws IOException {
        if (ahead == -2) {
            return from.read();
        }
        int next = ahead;
        ahead = -2;
        return next;
    }

    @Override
    public int read(char[] into, int start, int count) throws IOException {
        if (ahead == -2 || count == 0) {
            return from.read(into, start, count);
        }
        int next = read();
        if (next == -1) {
            return -1;
        }
        into[start] = (char) next;
        int more = from.read(into, start + 1, count - 1);
        return more == -1 ? 1 : more + 1;
    }

    /** The next line without its end, or null where there is none. */
    public String readLine() throws IOException {
        int c = read();
        if (c == -1) {
            return null;
        }
        StringBuilder line = new StringBuilder();
        while (c != -1 && c != '\n' && c != '\r') {
            line.append((char) c);
            c = read();
        }
        if (c == '\r') {
            int next = read();
            if (next != '\n') {
                ahead = next;
            }
        }
        return line.toString();
    }

    @Override
    public boolean ready() throws IOException {
        return ahead != -2 || from.ready();
    }

    @Override
    public void close() throws IOException {
        from.close();
    }
}
