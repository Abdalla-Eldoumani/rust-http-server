# Deployment Guide

Production deployment strategies, configuration, and best practices for the Rust HTTP Server.

## Quick Production Setup

### 1. Build for Production
```bash
# Build optimized release binary
cargo build --release

# Binary location
./target/release/server
```

### 2. Basic Production Configuration
```toml
# config.toml
[server]
host = "0.0.0.0"
port = 8080
max_connections = 5000

[database]
url = "sqlite:/var/lib/rust-server/production.db"
max_connections = 50

[auth]
jwt_secret = "${JWT_SECRET}"  # From environment
jwt_expiration_hours = 1

[logging]
level = "info"
format = "json"

[rate_limit]
enable = true
requests_per_minute = 1000
```

### 3. Environment Variables
```bash
export APP_AUTH_JWT_SECRET="$(openssl rand -hex 32)"
export RUST_LOG=info
export APP_SERVER_PORT=8080
```

### 4. Run
```bash
./target/release/server
```

## Docker Deployment

### Dockerfile
```dockerfile
# Multi-stage build for smaller image
FROM rust:1.70-slim as builder

# Install build dependencies
RUN apt-get update && apt-get install -y \
    pkg-config \
    libssl-dev \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /app

# Copy dependency files first for better caching
COPY Cargo.toml Cargo.lock ./
COPY core_lib/Cargo.toml ./core_lib/
COPY http_server/Cargo.toml ./http_server/

# Create dummy source files to build dependencies
RUN mkdir -p core_lib/src http_server/src && \
    echo "fn main() {}" > http_server/src/main.rs && \
    echo "pub fn dummy() {}" > core_lib/src/lib.rs

# Build dependencies
RUN cargo build --release && \
    rm -rf core_lib/src http_server/src

# Copy actual source code
COPY . .

# Build the application
RUN cargo build --release

# Runtime stage
FROM debian:bookworm-slim

# Install runtime dependencies
RUN apt-get update && apt-get install -y \
    ca-certificates \
    sqlite3 \
    && rm -rf /var/lib/apt/lists/*

# Create app user
RUN useradd -r -s /bin/false -m -d /var/lib/rust-server rust-server

# Create directories
RUN mkdir -p /var/lib/rust-server/data \
             /var/lib/rust-server/uploads \
             /var/lib/rust-server/temp && \
    chown -R rust-server:rust-server /var/lib/rust-server

# Copy binary
COPY --from=builder /app/target/release/server /usr/local/bin/server

# Copy configuration
COPY config.toml /etc/rust-server/config.toml

# Set user
USER rust-server
WORKDIR /var/lib/rust-server

# Environment variables
ENV APP_FILES_UPLOAD_DIR=/var/lib/rust-server/uploads
ENV APP_FILES_TEMP_DIR=/var/lib/rust-server/temp
ENV APP_DATABASE_URL=sqlite:/var/lib/rust-server/data/app.db

# Expose port
EXPOSE 8080

# Health check
HEALTHCHECK --interval=30s --timeout=3s --start-period=5s --retries=3 \
    CMD curl -f http://localhost:8080/health || exit 1

# Run server
CMD ["server"]
```

### Docker Compose
```yaml
version: '3.8'

services:
  rust-server:
    build: .
    ports:
      - "8080:8080"
    environment:
      - APP_AUTH_JWT_SECRET=${JWT_SECRET}
      - RUST_LOG=info
      - APP_SERVER_HOST=0.0.0.0
      - APP_SERVER_PORT=8080
    volumes:
      - rust_data:/var/lib/rust-server/data
      - rust_uploads:/var/lib/rust-server/uploads
    restart: unless-stopped
    healthcheck:
      test: ["CMD", "curl", "-f", "http://localhost:8080/health"]
      interval: 30s
      timeout: 10s
      retries: 3
      start_period: 40s

  # Optional: Reverse proxy
  nginx:
    image: nginx:alpine
    ports:
      - "80:80"
      - "443:443"
    volumes:
      - ./nginx.conf:/etc/nginx/nginx.conf:ro
      - ./ssl:/etc/nginx/ssl:ro
    depends_on:
      - rust-server
    restart: unless-stopped

volumes:
  rust_data:
  rust_uploads:
```

### Build and Run
```bash
# Build image
docker build -t rust-http-server .

# Run with Docker Compose
JWT_SECRET=$(openssl rand -hex 32) docker-compose up -d

# Check logs
docker-compose logs -f rust-server

# Check health
curl http://localhost:8080/health
```

## Systemd Service

### Service File
```ini
# /etc/systemd/system/rust-http-server.service
[Unit]
Description=Rust HTTP Server
Documentation=https://github.com/your-org/rust-http-server
After=network.target
Wants=network.target

[Service]
Type=simple
User=rust-server
Group=rust-server
WorkingDirectory=/opt/rust-http-server
ExecStart=/opt/rust-http-server/target/release/server
ExecReload=/bin/kill -HUP $MAINPID
KillMode=mixed
KillSignal=SIGTERM
TimeoutStopSec=30
Restart=always
RestartSec=5
StartLimitInterval=60
StartLimitBurst=3

# Security settings
NoNewPrivileges=true
PrivateTmp=true
ProtectSystem=strict
ProtectHome=true
ReadWritePaths=/var/lib/rust-server
ProtectKernelTunables=true
ProtectKernelModules=true
ProtectControlGroups=true

# Environment
Environment=RUST_LOG=info
Environment=APP_DATABASE_URL=sqlite:/var/lib/rust-server/data/app.db
Environment=APP_FILES_UPLOAD_DIR=/var/lib/rust-server/uploads
Environment=APP_FILES_TEMP_DIR=/var/lib/rust-server/temp
EnvironmentFile=-/etc/rust-http-server/environment

# Limits
LimitNOFILE=65536
LimitNPROC=4096

[Install]
WantedBy=multi-user.target
```

### Environment File
```bash
# /etc/rust-http-server/environment
APP_AUTH_JWT_SECRET=your-production-secret-here
APP_SERVER_HOST=127.0.0.1
APP_SERVER_PORT=8080
APP_SERVER_MAX_CONNECTIONS=5000
APP_DATABASE_MAX_CONNECTIONS=50
APP_RATE_LIMIT_REQUESTS_PER_MINUTE=1000
```

### Setup and Management
```bash
# Create user
sudo useradd -r -s /bin/false -m -d /var/lib/rust-server rust-server

# Create directories
sudo mkdir -p /opt/rust-http-server \
             /var/lib/rust-server/data \
             /var/lib/rust-server/uploads \
             /var/lib/rust-server/temp \
             /etc/rust-http-server

# Set permissions
sudo chown -R rust-server:rust-server /var/lib/rust-server
sudo chmod 755 /var/lib/rust-server/data
sudo chmod 755 /var/lib/rust-server/uploads

# Copy binary and config
sudo cp target/release/server /opt/rust-http-server/
sudo cp config.toml /opt/rust-http-server/
sudo chown -R rust-server:rust-server /opt/rust-http-server

# Install and start service
sudo systemctl daemon-reload
sudo systemctl enable rust-http-server
sudo systemctl start rust-http-server

# Check status
sudo systemctl status rust-http-server
sudo journalctl -u rust-http-server -f
```

## Reverse Proxy Setup

### Nginx Configuration
```nginx
# /etc/nginx/sites-available/rust-http-server
upstream rust_backend {
    server 127.0.0.1:8080;
    keepalive 32;
}

server {
    listen 80;
    server_name your-domain.com;
    
    # Redirect HTTP to HTTPS
    return 301 https://$server_name$request_uri;
}

server {
    listen 443 ssl http2;
    server_name your-domain.com;

    # SSL Configuration
    ssl_certificate /etc/ssl/certs/your-domain.crt;
    ssl_certificate_key /etc/ssl/private/your-domain.key;
    ssl_protocols TLSv1.2 TLSv1.3;
    ssl_ciphers ECDHE-RSA-AES256-GCM-SHA512:DHE-RSA-AES256-GCM-SHA512:ECDHE-RSA-AES256-GCM-SHA384:DHE-RSA-AES256-GCM-SHA384;
    ssl_prefer_server_ciphers off;
    ssl_session_cache shared:SSL:10m;
    ssl_session_timeout 10m;

    # Security headers
    add_header Strict-Transport-Security "max-age=31536000; includeSubDomains" always;
    add_header X-Frame-Options DENY always;
    add_header X-Content-Type-Options nosniff always;
    add_header X-XSS-Protection "1; mode=block" always;
    add_header Referrer-Policy "strict-origin-when-cross-origin" always;

    # Gzip compression
    gzip on;
    gzip_vary on;
    gzip_min_length 1024;
    gzip_types text/plain text/css text/xml text/javascript application/javascript application/xml+rss application/json;

    # Rate limiting
    limit_req_zone $binary_remote_addr zone=api:10m rate=10r/s;
    limit_req_zone $binary_remote_addr zone=auth:10m rate=5r/s;

    # Main application
    location / {
        proxy_pass http://rust_backend;
        proxy_http_version 1.1;
        proxy_set_header Upgrade $http_upgrade;
        proxy_set_header Connection 'upgrade';
        proxy_set_header Host $host;
        proxy_set_header X-Real-IP $remote_addr;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto $scheme;
        proxy_cache_bypass $http_upgrade;
        proxy_read_timeout 86400;
    }

    # WebSocket support
    location /ws {
        proxy_pass http://rust_backend;
        proxy_http_version 1.1;
        proxy_set_header Upgrade $http_upgrade;
        proxy_set_header Connection "upgrade";
        proxy_set_header Host $host;
        proxy_set_header X-Real-IP $remote_addr;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto $scheme;
        proxy_read_timeout 86400;
        proxy_send_timeout 86400;
    }

    # API rate limiting
    location /api/ {
        limit_req zone=api burst=20 nodelay;
        proxy_pass http://rust_backend;
        proxy_http_version 1.1;
        proxy_set_header Connection "";
        proxy_set_header Host $host;
        proxy_set_header X-Real-IP $remote_addr;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto $scheme;
    }

    # Auth endpoints with stricter rate limiting
    location /auth/ {
        limit_req zone=auth burst=5 nodelay;
        proxy_pass http://rust_backend;
        proxy_http_version 1.1;
        proxy_set_header Connection "";
        proxy_set_header Host $host;
        proxy_set_header X-Real-IP $remote_addr;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto $scheme;
    }

    # Static file serving (if needed)
    location /static/ {
        alias /var/www/rust-server/static/;
        expires 1y;
        add_header Cache-Control "public, immutable";
    }

    # Health check (no rate limiting)
    location /health {
        proxy_pass http://rust_backend;
        access_log off;
    }
}
```

### Apache Configuration
```apache
# /etc/apache2/sites-available/rust-http-server.conf
<VirtualHost *:80>
    ServerName your-domain.com
    Redirect permanent / https://your-domain.com/
</VirtualHost>

<VirtualHost *:443>
    ServerName your-domain.com
    
    # SSL Configuration
    SSLEngine on
    SSLCertificateFile /etc/ssl/certs/your-domain.crt
    SSLCertificateKeyFile /etc/ssl/private/your-domain.key
    SSLProtocol all -SSLv3 -TLSv1 -TLSv1.1
    SSLCipherSuite ECDHE-ECDSA-AES256-GCM-SHA384:ECDHE-RSA-AES256-GCM-SHA384
    
    # Security headers
    Header always set Strict-Transport-Security "max-age=31536000; includeSubDomains"
    Header always set X-Frame-Options DENY
    Header always set X-Content-Type-Options nosniff
    
    # Proxy configuration
    ProxyPreserveHost On
    ProxyRequests Off
    
    # Main application
    ProxyPass / http://127.0.0.1:8080/
    ProxyPassReverse / http://127.0.0.1:8080/
    
    # WebSocket support
    ProxyPass /ws ws://127.0.0.1:8080/ws
    ProxyPassReverse /ws ws://127.0.0.1:8080/ws
    
    # Enable modules
    LoadModule proxy_module modules/mod_proxy.so
    LoadModule proxy_http_module modules/mod_proxy_http.so
    LoadModule proxy_wstunnel_module modules/mod_proxy_wstunnel.so
</VirtualHost>
```

## Cloud Deployment

### AWS EC2 with Application Load Balancer
```yaml
# CloudFormation template
AWSTemplateFormatVersion: '2010-09-09'
Description: 'Rust HTTP Server deployment'

Parameters:
  InstanceType:
    Type: String
    Default: t3.medium
  KeyName:
    Type: AWS::EC2::KeyPair::KeyName

Resources:
  # Security Group
  SecurityGroup:
    Type: AWS::EC2::SecurityGroup
    Properties:
      GroupDescription: Security group for Rust HTTP Server
      SecurityGroupIngress:
        - IpProtocol: tcp
          FromPort: 22
          ToPort: 22
          CidrIp: 0.0.0.0/0
        - IpProtocol: tcp
          FromPort: 8080
          ToPort: 8080
          SourceSecurityGroupId: !Ref LoadBalancerSecurityGroup

  LoadBalancerSecurityGroup:
    Type: AWS::EC2::SecurityGroup
    Properties:
      GroupDescription: Security group for Load Balancer
      SecurityGroupIngress:
        - IpProtocol: tcp
          FromPort: 80
          ToPort: 80
          CidrIp: 0.0.0.0/0
        - IpProtocol: tcp
          FromPort: 443
          ToPort: 443
          CidrIp: 0.0.0.0/0

  # Launch Template
  LaunchTemplate:
    Type: AWS::EC2::LaunchTemplate
    Properties:
      LaunchTemplateData:
        ImageId: ami-0abcdef1234567890  # Amazon Linux 2
        InstanceType: !Ref InstanceType
        KeyName: !Ref KeyName
        SecurityGroupIds:
          - !Ref SecurityGroup
        UserData:
          Fn::Base64: !Sub |
            #!/bin/bash
            yum update -y
            yum install -y docker
            systemctl start docker
            systemctl enable docker
            usermod -a -G docker ec2-user
            
            # Install Docker Compose
            curl -L "https://github.com/docker/compose/releases/download/1.29.2/docker-compose-$(uname -s)-$(uname -m)" -o /usr/local/bin/docker-compose
            chmod +x /usr/local/bin/docker-compose
            
            # Deploy application
            mkdir -p /opt/rust-server
            cd /opt/rust-server
            
            # Create docker-compose.yml (you'd typically pull from S3 or Git)
            cat > docker-compose.yml << 'EOF'
            version: '3.8'
            services:
              rust-server:
                image: your-registry/rust-http-server:latest
                ports:
                  - "8080:8080"
                environment:
                  - APP_AUTH_JWT_SECRET=${JWT_SECRET}
                  - RUST_LOG=info
                volumes:
                  - /opt/rust-server/data:/var/lib/rust-server/data
                restart: unless-stopped
            EOF
            
            # Start application
            JWT_SECRET=$(openssl rand -hex 32) docker-compose up -d

  # Auto Scaling Group
  AutoScalingGroup:
    Type: AWS::AutoScaling::AutoScalingGroup
    Properties:
      LaunchTemplate:
        LaunchTemplateId: !Ref LaunchTemplate
        Version: !GetAtt LaunchTemplate.LatestVersionNumber
      MinSize: 1
      MaxSize: 3
      DesiredCapacity: 2
      TargetGroupARNs:
        - !Ref TargetGroup
      AvailabilityZones:
        - us-west-2a
        - us-west-2b

  # Application Load Balancer
  LoadBalancer:
    Type: AWS::ElasticLoadBalancingV2::LoadBalancer
    Properties:
      Type: application
      Scheme: internet-facing
      SecurityGroups:
        - !Ref LoadBalancerSecurityGroup
      Subnets:
        - subnet-12345678
        - subnet-87654321

  TargetGroup:
    Type: AWS::ElasticLoadBalancingV2::TargetGroup
    Properties:
      Port: 8080
      Protocol: HTTP
      HealthCheckPath: /health
      HealthCheckIntervalSeconds: 30
      HealthyThresholdCount: 2
      UnhealthyThresholdCount: 3
      VpcId: vpc-12345678

  Listener:
    Type: AWS::ElasticLoadBalancingV2::Listener
    Properties:
      DefaultActions:
        - Type: forward
          TargetGroupArn: !Ref TargetGroup
      LoadBalancerArn: !Ref LoadBalancer
      Port: 80
      Protocol: HTTP
```

### Google Cloud Run
```yaml
# cloudbuild.yaml
steps:
  # Build the container image
  - name: 'gcr.io/cloud-builders/docker'
    args: ['build', '-t', 'gcr.io/$PROJECT_ID/rust-http-server:$COMMIT_SHA', '.']
  
  # Push the container image to Container Registry
  - name: 'gcr.io/cloud-builders/docker'
    args: ['push', 'gcr.io/$PROJECT_ID/rust-http-server:$COMMIT_SHA']
  
  # Deploy container image to Cloud Run
  - name: 'gcr.io/google.com/cloudsdktool/cloud-sdk'
    entrypoint: gcloud
    args:
      - 'run'
      - 'deploy'
      - 'rust-http-server'
      - '--image'
      - 'gcr.io/$PROJECT_ID/rust-http-server:$COMMIT_SHA'
      - '--region'
      - 'us-central1'
      - '--platform'
      - 'managed'
      - '--allow-unauthenticated'
      - '--set-env-vars'
      - 'APP_AUTH_JWT_SECRET=$$JWT_SECRET'
      - '--memory'
      - '512Mi'
      - '--cpu'
      - '1'
      - '--max-instances'
      - '10'

substitutions:
  _JWT_SECRET: 'your-secret-here'
```

## Monitoring and Logging

### Prometheus Metrics
```yaml
# prometheus.yml
global:
  scrape_interval: 15s

scrape_configs:
  - job_name: 'rust-http-server'
    static_configs:
      - targets: ['localhost:8080']
    metrics_path: '/api/metrics'
    scrape_interval: 30s
```

### Grafana Dashboard
```json
{
  "dashboard": {
    "title": "Rust HTTP Server",
    "panels": [
      {
        "title": "Request Rate",
        "type": "graph",
        "targets": [
          {
            "expr": "rate(http_requests_total[5m])",
            "legendFormat": "{{method}} {{endpoint}}"
          }
        ]
      },
      {
        "title": "Response Time",
        "type": "graph",
        "targets": [
          {
            "expr": "histogram_quantile(0.95, rate(http_request_duration_seconds_bucket[5m]))",
            "legendFormat": "95th percentile"
          }
        ]
      }
    ]
  }
}
```

### Log Aggregation with ELK Stack
```yaml
# docker-compose.logging.yml
version: '3.8'

services:
  elasticsearch:
    image: docker.elastic.co/elasticsearch/elasticsearch:7.15.0
    environment:
      - discovery.type=single-node
      - "ES_JAVA_OPTS=-Xms512m -Xmx512m"
    volumes:
      - elasticsearch_data:/usr/share/elasticsearch/data

  logstash:
    image: docker.elastic.co/logstash/logstash:7.15.0
    volumes:
      - ./logstash.conf:/usr/share/logstash/pipeline/logstash.conf
    depends_on:
      - elasticsearch

  kibana:
    image: docker.elastic.co/kibana/kibana:7.15.0
    ports:
      - "5601:5601"
    environment:
      - ELASTICSEARCH_HOSTS=http://elasticsearch:9200
    depends_on:
      - elasticsearch

  rust-server:
    build: .
    environment:
      - RUST_LOG=info
      - LOG_FORMAT=json
    logging:
      driver: "json-file"
      options:
        max-size: "10m"
        max-file: "3"

volumes:
  elasticsearch_data:
```

## Security Hardening

### Production Security Checklist
- [ ] Use HTTPS/TLS encryption
- [ ] Generate strong JWT secrets
- [ ] Enable rate limiting
- [ ] Configure CORS properly
- [ ] Set security headers
- [ ] Use non-root user
- [ ] Restrict file permissions
- [ ] Enable firewall rules
- [ ] Regular security updates
- [ ] Monitor for vulnerabilities

### Environment Security
```bash
# Generate secure JWT secret
JWT_SECRET=$(openssl rand -hex 32)

# Set restrictive file permissions
chmod 600 /etc/rust-http-server/environment
chown rust-server:rust-server /etc/rust-http-server/environment

# Configure firewall
ufw allow 22/tcp
ufw allow 80/tcp
ufw allow 443/tcp
ufw deny 8080/tcp  # Block direct access
ufw enable
```

## Performance Optimization

### Production Configuration
```toml
[server]
max_connections = 10000
request_timeout_seconds = 30

[database]
max_connections = 100
min_connections = 20

[cache]
max_size = 10000
default_ttl_seconds = 3600

[jobs]
max_workers = 16
queue_size = 10000
```

### System Tuning
```bash
# Increase file descriptor limits
echo "rust-server soft nofile 65536" >> /etc/security/limits.conf
echo "rust-server hard nofile 65536" >> /etc/security/limits.conf

# Optimize TCP settings
echo "net.core.somaxconn = 65536" >> /etc/sysctl.conf
echo "net.ipv4.tcp_max_syn_backlog = 65536" >> /etc/sysctl.conf
sysctl -p
```

## Backup and Recovery

### Database Backup
```bash
#!/bin/bash
# backup.sh
BACKUP_DIR="/var/backups/rust-server"
DB_PATH="/var/lib/rust-server/data/app.db"
DATE=$(date +%Y%m%d_%H%M%S)

mkdir -p "$BACKUP_DIR"
sqlite3 "$DB_PATH" ".backup $BACKUP_DIR/app_$DATE.db"
gzip "$BACKUP_DIR/app_$DATE.db"

# Keep only last 30 days
find "$BACKUP_DIR" -name "app_*.db.gz" -mtime +30 -delete
```

### Automated Backups
```bash
# Add to crontab
0 2 * * * /opt/rust-server/backup.sh
```

## Troubleshooting

### Common Issues

#### Port Already in Use
```bash
# Find process using port
sudo lsof -i :8080
sudo netstat -tulpn | grep :8080

# Kill process
sudo kill -9 <PID>
```

#### Database Locked
```bash
# Check for WAL files
ls -la /var/lib/rust-server/data/

# Restart service
sudo systemctl restart rust-http-server
```

#### High Memory Usage
```bash
# Monitor memory
htop
free -h

# Check for memory leaks
valgrind --tool=memcheck ./target/release/server
```

#### SSL Certificate Issues
```bash
# Test SSL
openssl s_client -connect your-domain.com:443

# Renew Let's Encrypt
certbot renew --nginx
```

### Log Analysis
```bash
# View service logs
sudo journalctl -u rust-http-server -f

# Search for errors
sudo journalctl -u rust-http-server | grep ERROR

# View access logs (if using nginx)
tail -f /var/log/nginx/access.log
```