# Use a Rust base image with Cargo installed
FROM rust:latest AS builder

# Set the working directory inside the container
WORKDIR /usr/src/app

COPY ./ ./

# Build your application
RUN cargo build --release

# Start a new stage to create a smaller image without unnecessary build dependencies
FROM debian

# Set the working directory
WORKDIR /usr/src/app

RUN apt-get update && apt-get install -y ca-certificates

# Copy the built binary from the previous stage
COPY --from=builder /usr/src/app/target/release/uploadarr ./

# Command to run the application
CMD ["./uploadarr"]
