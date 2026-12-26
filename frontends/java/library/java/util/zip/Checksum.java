package library.java.util.zip;

/** A number that tells whether bytes are still the same. */
public interface Checksum {
    void update(int b);

    void update(byte[] bytes, int from, int count);

    default void update(byte[] bytes) {
        update(bytes, 0, bytes.length);
    }

    long getValue();

    void reset();
}
