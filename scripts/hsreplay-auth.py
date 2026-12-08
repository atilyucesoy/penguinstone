#!/usr/bin/env python3
"""
HSReplay OAuth Authentication Script

This script authenticates with HSReplay.net using OAuth 2.0 and saves
the token for use by the Battlegrounds Tracker.

Usage:
    python scripts/hsreplay-auth.py

The script will:
1. Open your browser to HSReplay.net for authorization
2. Ask you to copy the authorization code from the page
3. Exchange the authorization code for access tokens
4. Save the tokens to ~/.local/share/battlegrounds-tracker/hsreplay_oauth.json
"""

import json
import os
import secrets
import sys
import urllib.parse
import webbrowser
from datetime import datetime, timezone
from pathlib import Path

try:
    import requests
except ImportError:
    print("Error: 'requests' library is required.")
    print("Install it with: pip install requests")
    sys.exit(1)

# OAuth Configuration
# Using the HSTracker client ID with out-of-band (OOB) flow
# This displays the auth code on a webpage for the user to copy
HSREPLAY_CLIENT_ID = "pk_live_IB0TiMMT8qrwIJ4G6eVHYaAi"
HSREPLAY_AUTH_URL = "https://hsreplay.net/oauth2/authorize/"
HSREPLAY_TOKEN_URL = "https://hsreplay.net/oauth2/token/"
HSREPLAY_ACCOUNT_URL = "https://api.hsreplay.net/api/v1/account/"

# Out-of-band redirect - shows code on webpage for user to copy
OOB_REDIRECT_URI = "urn:ietf:wg:oauth:2.0:oob"


def get_data_dir() -> Path:
    """Get the XDG data directory for storing tokens.

    Matches the Rust code which uses:
    directories::ProjectDirs::from("net", "hsreplay", "battlegrounds-tracker")

    On Linux this creates: ~/.local/share/battlegrounds-tracker/
    """
    xdg_data = os.environ.get("XDG_DATA_HOME")
    if xdg_data:
        base = Path(xdg_data)
    else:
        base = Path.home() / ".local" / "share"

    return base / "battlegrounds-tracker"


def build_auth_url(state: str) -> str:
    """Build the OAuth authorization URL."""
    params = {
        "response_type": "code",
        "client_id": HSREPLAY_CLIENT_ID,
        "redirect_uri": OOB_REDIRECT_URI,
        "scope": "fullaccess",
        "state": state,
    }
    return f"{HSREPLAY_AUTH_URL}?{urllib.parse.urlencode(params)}"


def exchange_code_for_token(code: str) -> dict:
    """Exchange authorization code for access token."""
    data = {
        "grant_type": "authorization_code",
        "code": code,
        "redirect_uri": OOB_REDIRECT_URI,
        "client_id": HSREPLAY_CLIENT_ID,
    }

    headers = {
        "Content-Type": "application/x-www-form-urlencoded",
        "User-Agent": "BattlegroundsTracker/0.1.0",
    }

    response = requests.post(HSREPLAY_TOKEN_URL, data=data, headers=headers)
    response.raise_for_status()
    return response.json()


def get_account_info(access_token: str) -> dict:
    """Fetch account information to get Tier7 status and account IDs."""
    headers = {
        "Authorization": f"Bearer {access_token}",
        "User-Agent": "BattlegroundsTracker/0.1.0",
    }

    response = requests.get(HSREPLAY_ACCOUNT_URL, headers=headers)
    response.raise_for_status()
    return response.json()


def save_oauth_data(token_data: dict, account_info: dict, data_dir: Path):
    """Save OAuth data in the format expected by the Rust application."""
    data_dir.mkdir(parents=True, exist_ok=True)

    # Extract Blizzard account IDs from account info
    account_hi = None
    account_lo = None
    blizzard_accounts = account_info.get("blizzard_accounts", [])
    if blizzard_accounts:
        # Use the first Blizzard account
        account = blizzard_accounts[0]
        account_hi = account.get("account_hi")
        account_lo = account.get("account_lo")

    # Check for Tier7 subscription
    is_tier7 = account_info.get("is_premium", False) or account_info.get(
        "tier7", {}
    ).get("is_active", False)

    oauth_data = {
        "token_data": {
            "access_token": token_data["access_token"],
            "refresh_token": token_data.get("refresh_token"),
            "expires_in": token_data.get("expires_in", 3600),
            "token_type": token_data.get("token_type", "Bearer"),
            "scope": token_data.get("scope", "fullaccess"),
        },
        "token_data_created_at": datetime.now(timezone.utc).isoformat(),
        "is_tier7": is_tier7,
        "account_hi": account_hi,
        "account_lo": account_lo,
    }

    token_path = data_dir / "hsreplay_oauth.json"
    with open(token_path, "w") as f:
        json.dump(oauth_data, f, indent=2)

    # Set restrictive permissions (readable only by owner)
    os.chmod(token_path, 0o600)

    return token_path, oauth_data


def main():
    print("=" * 60)
    print("HSReplay OAuth Authentication")
    print("=" * 60)
    print()

    # Generate state for CSRF protection
    state = secrets.token_urlsafe(16)

    # Build authorization URL
    auth_url = build_auth_url(state)

    print("Opening browser for HSReplay.net authorization...")
    print()
    print("If the browser doesn't open, visit this URL manually:")
    print()
    print(f"  {auth_url}")
    print()

    # Open browser
    webbrowser.open(auth_url)

    print("-" * 60)
    print()
    print("INSTRUCTIONS:")
    print("1. Log in to HSReplay.net if prompted")
    print("2. Click 'Authorize' to grant access")
    print("3. You will see a page with an authorization code")
    print("4. Copy the code and paste it below")
    print()
    print("-" * 60)
    print()

    # Get the authorization code from user
    try:
        auth_code = input("Paste the authorization code here: ").strip()
    except KeyboardInterrupt:
        print("\nCancelled by user.")
        sys.exit(1)

    if not auth_code:
        print("Error: No authorization code provided.")
        sys.exit(1)

    print()
    print("Exchanging authorization code for access token...")

    try:
        token_data = exchange_code_for_token(auth_code)
    except requests.RequestException as e:
        print(f"Failed to exchange code for token: {e}")
        if hasattr(e, "response") and e.response is not None:
            print(f"Response: {e.response.text}")
        sys.exit(1)

    print("Access token received!")
    print()

    # Get account info
    print("Fetching account information...")
    try:
        account_info = get_account_info(token_data["access_token"])
    except requests.RequestException as e:
        print(f"Warning: Failed to fetch account info: {e}")
        account_info = {}

    # Save tokens
    data_dir = get_data_dir()
    token_path, oauth_data = save_oauth_data(token_data, account_info, data_dir)

    print()
    print("=" * 60)
    print("Authentication successful!")
    print("=" * 60)
    print()
    print(f"Token saved to: {token_path}")
    print()
    print("Account details:")
    print(f"  - Tier7 Premium: {'Yes' if oauth_data['is_tier7'] else 'No'}")
    if oauth_data["account_hi"] and oauth_data["account_lo"]:
        print(
            f"  - Blizzard Account: {oauth_data['account_hi']}#{oauth_data['account_lo']}"
        )
    else:
        print("  - Blizzard Account: Not linked")
    print()
    print("Token expires in:", token_data.get("expires_in", "unknown"), "seconds")
    if token_data.get("refresh_token"):
        print("Refresh token: Available (can be refreshed automatically)")
    print()
    print("You can now run the Battlegrounds Tracker!")
    print()


if __name__ == "__main__":
    main()
