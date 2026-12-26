package library.java.nio;

/** Which byte of a number comes first. */
public enum ByteOrder {
    BIG_ENDIAN, LITTLE_ENDIAN;

    public static ByteOrder nativeOrder() {
        return LITTLE_ENDIAN;
    }
}
