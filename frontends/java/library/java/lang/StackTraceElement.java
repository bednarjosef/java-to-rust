package library.java.lang;

/** A place in the program that was running. Which ones were is not known, so there never is one. */
public final class StackTraceElement {
    private final String className;
    private final String methodName;
    private final String fileName;
    private final int lineNumber;

    public StackTraceElement(String className, String methodName, String fileName, int lineNumber) {
        this.className = className;
        this.methodName = methodName;
        this.fileName = fileName;
        this.lineNumber = lineNumber;
    }

    /** What {@code getStackTrace()} gives: Java allows for places that are left out. */
    public static StackTraceElement[] none() {
        return new StackTraceElement[0];
    }

    public String getClassName() {
        return className;
    }

    public String getMethodName() {
        return methodName;
    }

    public String getFileName() {
        return fileName;
    }

    public int getLineNumber() {
        return lineNumber;
    }

    @Override
    public String toString() {
        return className + "." + methodName + "(" + (fileName == null ? "Unknown Source" : fileName)
                + (fileName == null || lineNumber < 0 ? "" : ":" + lineNumber) + ")";
    }
}
