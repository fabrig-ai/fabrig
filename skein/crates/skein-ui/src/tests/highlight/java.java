final class Label {
    synchronized String read() {
        return "a\\b"; // escaped backslash
    }
}
