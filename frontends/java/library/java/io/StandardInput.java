package library.java.io;

import java.io.IOException;

/** Reads the bytes that the program is given, line by line. */
public class StandardInput extends InputStream {
    public static final StandardInput IN = new StandardInput();

    private byte[] line = new byte[0];
    private int at;

    @Override
    public int read() throws IOException {
        if (at == line.length) {
            String next = new java.io.BufferedReader(new java.io.InputStreamReader(System.in)).readLine();
            if (next == null) {
                return -1;
            }
            line = (next + "\n").getBytes();
            at = 0;
        }
        return line[at++] & 0xff;
    }

    @Override
    public int available() {
        return line.length - at;
    }
}
